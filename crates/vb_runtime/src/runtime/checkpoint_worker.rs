//! Optional maintenance, separate from the live engine. Only a durable journal
//! prefix enters the replay. Dropping this worker never loses runtime state.
#![forbid(unsafe_code)]

use super::recovery_fold::{RecoveryFold, RunKnowledge};
use super::run_image::{HeadRows, RunImage};
use super::{RunId, Runtime, RuntimeError, RuntimeResult};
use crate::recovery::image::{ImageRefusal, MAX_IMAGE_BYTES};
use crate::recovery::readers::read;
use indexmap::IndexMap;
use std::sync::Arc;
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

use crate::shard::checkpoint_due;
mod progress;
use progress::Progress;

// The driver borrows its validated plan. Keep both across turns, including
// turns that end mid-step where a serializable image would be invalid.
self_cell::self_cell! {
    struct Replay {
        owner: RunKnowledge,
        #[not_covariant]
        dependent: RecoveryFold,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckpointTurn {
    Idle,
    Replayed(u64),
    Stored,
    TooLarge,
    Discarded,
    Failed,
}

#[derive(Clone, Copy)]
struct Target {
    run: RunId,
    attempt: u16,
    rows: u64,
}

struct Job {
    db: Arc<FjallJournal>,
    target: Target,
    last: u64,
    every: u64,
    next: u64,
    replay: Replay,
    pause: Option<RunImage>,
}

/// One job per server. Scheduling hints are bounded and never authorize a read.
#[derive(Default)]
pub struct CheckpointWorker {
    every: u64,
    cap: usize,
    shard: usize,
    slot: usize,
    progress: IndexMap<RunId, Progress>,
    job: Option<Box<Job>>,
    oversized: u64,
    failures: u64,
}

impl CheckpointWorker {
    #[must_use]
    pub fn new(every_rows: u64, max_bytes: usize) -> Self {
        Self {
            every: every_rows,
            cap: max_bytes.min(MAX_IMAGE_BYTES),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn oversized(&self) -> u64 {
        self.oversized
    }

    #[must_use]
    pub fn failures(&self) -> u64 {
        self.failures
    }

    /// Call only between server turns, after a successful durable queue flush.
    /// A maintenance failure is not a refusal of the run itself.
    pub fn turn(&mut self, runtime: &Runtime) -> CheckpointTurn {
        if self.every == 0 {
            return CheckpointTurn::Idle;
        }
        match self.step(runtime) {
            Ok(CheckpointTurn::TooLarge) => {
                self.oversized = self.oversized.saturating_add(1);
                CheckpointTurn::TooLarge
            }
            Ok(outcome) => outcome,
            Err(_) => {
                self.failures = self.failures.saturating_add(1);
                CheckpointTurn::Failed
            }
        }
    }

    fn step(&mut self, runtime: &Runtime) -> RuntimeResult<CheckpointTurn> {
        if let Some(mut job) = self.job.take() {
            if !job.live(runtime) {
                return Ok(CheckpointTurn::Discarded);
            }
            if job.next == job.target.rows {
                let outcome = job.write(self.cap)?;
                if outcome == CheckpointTurn::Stored
                    && let Some(image) = job.pause.as_ref()
                    && let Some(progress) = self.progress.get_mut(&job.target.run)
                {
                    progress.published(image.covers().last.get().saturating_add(1));
                } else if outcome == CheckpointTurn::TooLarge
                    && let Some(progress) = self.progress.get_mut(&job.target.run)
                {
                    progress.oversized(job.target.rows);
                }
                return Ok(outcome);
            }
            let rows = job.advance()?;
            self.job = Some(job);
            return Ok(CheckpointTurn::Replayed(rows));
        }
        let Some(target) = self.pick(runtime) else {
            return Ok(CheckpointTurn::Idle);
        };
        self.begin(runtime, target)
    }

    fn pick(&mut self, runtime: &Runtime) -> Option<Target> {
        let mut shard = runtime.shards.get(self.shard)?;
        let mut selected = shard.active_runs_iter().nth(self.slot);
        if selected.is_none() {
            self.slot = 0;
            self.shard = self.shard.saturating_add(1);
            if self.shard >= runtime.shards.len() {
                self.shard = 0;
            }
            shard = runtime.shards.get(self.shard)?;
            selected = shard.active_runs_iter().next();
        }
        let (&run, state) = selected?;
        self.slot = self.slot.saturating_add(1);
        Some(Target {
            run,
            attempt: state.run_attempt.get(),
            rows: shard.journal_sequence_for(run).get(),
        })
    }

    fn begin(&mut self, runtime: &Runtime, target: Target) -> RuntimeResult<CheckpointTurn> {
        let mut progress = self.progress.get(&target.run).copied().unwrap_or_default();
        if !progress.ready(target.rows, self.every) {
            return Ok(CheckpointTurn::Idle);
        }
        let db = runtime.recovery_storage_journal()?;
        // The shard cursor includes queued rows. Never infer durability from it.
        let end = EventSeq::new(target.rows.saturating_sub(1));
        if db.get_event_bytes(target.run, end)?.is_none() {
            return Ok(CheckpointTurn::Idle);
        }
        // Back off only this exact prefix on failure or a mid-step ending.
        progress.started(target.rows);
        self.remember(target.run, progress);
        db.persist_strict()?;
        let job = Job::start(runtime, db, target, progress.interval_base(), self.every)?;
        let count = job.next;
        self.job = Some(Box::new(job));
        Ok(CheckpointTurn::Replayed(count))
    }

    fn remember(&mut self, run: RunId, progress: Progress) {
        // A forgotten entry only costs a later replay. Refresh in FIFO order.
        let _old = self.progress.shift_remove(&run);
        if self.progress.len() >= 4096 {
            let _evicted = self.progress.shift_remove_index(0);
        }
        let _old = self.progress.insert(run, progress);
    }
}

impl Job {
    fn start(
        runtime: &Runtime,
        db: Arc<FjallJournal>,
        target: Target,
        last: u64,
        every: u64,
    ) -> RuntimeResult<Self> {
        // Only the admission prefix is needed to load the immutable plan.
        let mut head = Vec::new();
        for index in 0..target.rows.min(8) {
            head.push(row(&db, target.run, index)?);
        }
        let known = runtime.run_knowledge(target.run, &read(HeadRows::default(), &head))?;
        let mut job = Self {
            db,
            target,
            last,
            every,
            next: 0,
            replay: Replay::new(known, |facts| RecoveryFold::new(facts)),
            pause: None,
        };
        for event in head {
            job.push(&event)?;
        }
        job.through(checkpoint_due::end(0, target.rows))?;
        Ok(job)
    }

    fn live(&self, runtime: &Runtime) -> bool {
        let target = self.target;
        runtime
            .recovery_storage_journal()
            .is_ok_and(|db| Arc::ptr_eq(&self.db, &db))
            && runtime.shard_for_run(target.run).is_ok_and(|shard| {
                shard
                    .run_state_get(target.run)
                    .is_some_and(|state| state.run_attempt.get() == target.attempt)
                    && shard.journal_sequence_for(target.run).get() >= target.rows
            })
    }

    fn advance(&mut self) -> RuntimeResult<u64> {
        let start = self.next;
        self.through(checkpoint_due::end(start, self.target.rows))?;
        Ok(self.next.saturating_sub(start))
    }

    fn through(&mut self, end: u64) -> RuntimeResult<()> {
        for index in self.next..end {
            let event = row(&self.db, self.target.run, index)?;
            self.push(&event)?;
        }
        Ok(())
    }

    fn push(&mut self, event: &JournalEvent) -> RuntimeResult<()> {
        let rows = self.next.saturating_add(1);
        let eligible = checkpoint_due::due(rows, self.last, self.every, true);
        let image = self.replay.with_dependent_mut(|_, fold| {
            fold.push(event);
            fold.checkpoint_pause(eligible)
        })?;
        if checkpoint_due::due(rows, self.last, self.every, image.is_some()) {
            self.pause = image;
        }
        self.next = rows;
        Ok(())
    }

    fn write(&self, cap: usize) -> RuntimeResult<CheckpointTurn> {
        let Some(image) = self.pause.as_ref() else {
            return Ok(CheckpointTurn::Discarded);
        };
        let bytes = match image.store() {
            Ok(bytes) if bytes.len() <= cap => bytes,
            Ok(_) | Err(ImageRefusal::TooLarge) => return Ok(CheckpointTurn::TooLarge),
            Err(_) => return Err(RuntimeError::EncodeFailed),
        };
        self.db
            .put_checkpoint(self.target.run, image.covers().last, &bytes)?;
        Ok(CheckpointTurn::Stored)
    }
}

fn row(db: &FjallJournal, run: RunId, index: u64) -> RuntimeResult<JournalEvent> {
    let seq = EventSeq::new(index);
    let bytes = db
        .get_event_bytes(run, seq)?
        .ok_or(RuntimeError::RecoveryNotAvailable)?;
    let event = vb_storage::journal::parse_event(&bytes)?;
    if event.run_id() != run || event.seq() != seq {
        return Err(RuntimeError::InvalidRecoveryHydration);
    }
    Ok(event)
}
