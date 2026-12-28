use super::*;
use crate::recovery::readers::{CollectRows, JournalBytes, RowReader, RunTenant};
use crate::run_checkpoint::RunCheckpointV1;
use crate::runtime::retry_recovery::checkpoint_place::{Claim, Record};
use std::num::NonZeroU16;
use vb_storage::JournalEvent;
use vb_storage::recovery::complete_scalar::RetryRewindPoint;

/// A run that an operator retried, with every attempt in its history shown to
/// start from the durable checkpoint that authorised it.
pub(super) struct RetriedRun {
    attempt: NonZeroU16,
    points: Vec<RetryRewindPoint>,
}

pub(in crate::runtime) fn was_retried(events: &[JournalEvent]) -> bool {
    events
        .iter()
        .any(|event| matches!(event, JournalEvent::RetryCheckpoint { .. }))
}

/// The attempts of a run and the checkpoints that they start from. A checkpoint counts from
/// the row behind it on: one that no attempt started from yet authorises nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct RetriedRows {
    attempts: attempts::RunAttemptRows,
    /// The attempt of the newest step.
    newest: Option<NonZeroU16>,
    last_failure: Option<(RunId, u64, u16)>,
    unused: Option<(Box<JournalEvent>, RuntimeResult<RetryRewindPoint>)>,
    retried: bool,
    used: Vec<RetryRewindPoint>,
    refusal: Option<RuntimeError>,
}

/// What the readers beside this one know behind the same row.
#[derive(Clone, Copy)]
pub(super) struct Accounts<'a> {
    pub(super) bytes: JournalBytes,
    pub(super) collect: &'a CollectRows,
    pub(super) tenant: RunTenant,
}

/// What a later row still needs of the attempts before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct StoredAttempts {
    attempts: attempts::RunAttemptRows,
    newest: Option<NonZeroU16>,
    last_failure: Option<(RunId, u64, u16)>,
    retried: bool,
}

impl RetriedRows {
    /// Nothing while a checkpoint is unused or not handed on, or when one was refused.
    pub(super) fn stored(&self) -> Option<StoredAttempts> {
        let settled = self.unused.is_none() && self.used.is_empty() && self.refusal.is_none();
        settled.then_some(StoredAttempts {
            attempts: self.attempts,
            newest: self.newest,
            last_failure: self.last_failure,
            retried: self.retried,
        })
    }

    pub(super) fn from_stored(stored: StoredAttempts) -> Self {
        Self {
            attempts: stored.attempts,
            newest: stored.newest,
            last_failure: stored.last_failure,
            retried: stored.retried,
            ..Self::default()
        }
    }

    pub(super) fn push(&mut self, row: &JournalEvent, facts: &RunFacts<'_>, at: Accounts<'_>) {
        self.use_checkpoint();
        match row {
            JournalEvent::RetryCheckpoint { .. } => {
                let point = self.proven_point(row, facts, at);
                self.unused = Some((Box::new(row.clone()), point));
                return;
            }
            JournalEvent::StepStarted { attempt, .. } => {
                self.newest = NonZeroU16::new(*attempt).or(self.newest);
            }
            JournalEvent::RunFailedEvent { run, seq, attempt } => {
                self.last_failure = Some((*run, seq.get(), *attempt));
            }
            _ => {}
        }
        self.attempts.push(row);
    }

    /// The next attempt has begun to write.
    fn use_checkpoint(&mut self) {
        let Some((row, point)) = self.unused.take() else {
            return;
        };
        self.attempts.push(&row);
        self.retried = true;
        match point {
            Ok(point) => self.used.push(point),
            Err(refusal) => {
                self.refusal.get_or_insert(refusal);
            }
        }
    }

    /// The points of the attempts that began since the last call.
    pub(super) fn take_used(&mut self) -> Vec<RetryRewindPoint> {
        std::mem::take(&mut self.used)
    }

    fn proven_point(
        &self,
        row: &JournalEvent,
        facts: &RunFacts<'_>,
        at: Accounts<'_>,
    ) -> RuntimeResult<RetryRewindPoint> {
        let JournalEvent::RetryCheckpoint { step, attempt, .. } = row else {
            return Err(checkpoint_mismatch());
        };
        let checkpoint = self.durable_checkpoint(facts.run, row)?;
        retry_recovery::validate_operator_checkpoint(&checkpoint, facts, at.tenant.tenant())?;
        validate_accounting(&checkpoint, facts.origin, at)?;
        Ok(rewind_point(*attempt, *step, checkpoint))
    }

    /// Returns nothing for a run in its first attempt.
    pub(super) fn prove(&self) -> RuntimeResult<Option<RetriedRun>> {
        if !self.retried {
            return Ok(None);
        }
        self.attempts.validate()?;
        if let Some(refusal) = &self.refusal {
            return Err(refusal.clone());
        }
        Ok(Some(RetriedRun {
            attempt: self.newest.ok_or_else(checkpoint_mismatch)?,
            points: self.used.clone(),
        }))
    }

    fn durable_checkpoint(
        &self,
        run: RunId,
        event: &JournalEvent,
    ) -> RuntimeResult<RunCheckpointV1> {
        let JournalEvent::RetryCheckpoint {
            run: durable_run,
            seq,
            attempt,
            step,
            payload_digest,
            payload,
        } = event
        else {
            return Err(checkpoint_mismatch());
        };
        let checkpoint = decode_durable_checkpoint(payload, payload_digest)?;
        let (claim, record) =
            self.checkpoint_record(run, (*durable_run, *attempt, seq.get()), &checkpoint);
        require_place(retry_recovery::checkpoint_place::belongs(claim, record))?;
        if checkpoint.retry_step != *step {
            return Err(checkpoint_mismatch());
        }
        Ok(checkpoint)
    }

    /// The checkpoint is the newest row, so what failed is what failed last.
    fn checkpoint_record(
        &self,
        run: RunId,
        (durable_run, attempt, at): (RunId, u16, u64),
        checkpoint: &RunCheckpointV1,
    ) -> (Claim, Record) {
        let claim = Claim {
            prior: checkpoint.prior_seq,
            attempt: checkpoint.run_attempt.get(),
        };
        let failure = self
            .last_failure
            .filter(|(of, seq, _)| *of == run && *seq == checkpoint.prior_seq);
        let record = Record {
            same_run: durable_run == run,
            attempt,
            at,
            head: Some(at),
            failed: failure.map(|(_, _, attempt)| attempt),
        };
        (claim, record)
    }
}

impl RetriedRun {
    pub(super) const fn attempt(&self) -> NonZeroU16 {
        self.attempt
    }

    /// Replays every attempt. The replay refuses a history whose state at a
    /// retry differs from the checkpoint that the retry started from.
    pub(super) fn replay(
        &self,
        events: &[JournalEvent],
        workflow: &CompiledWorkflow,
        inputs: &crate::recovery::RecoveredRetainedInputs,
    ) -> RuntimeResult<RecoveredSeedEvidence> {
        let evidence = vb_storage::recovery::replay_retried_run(
            events,
            workflow,
            inputs.initial_inputs(),
            inputs.store_checkpoint().as_ref(),
            &self.points,
        )
        .map_err(|error| RuntimeError::Recovery {
            error: error.to_string(),
        })?;
        Ok(RecoveredSeedEvidence {
            run_attempt: self.attempt,
            ..Runtime::replayed_seed_evidence(events, workflow, evidence)?
        })
    }
}

/// A checkpoint that no attempt started from yet authorises nothing.
fn without_unused_checkpoint(events: &[JournalEvent]) -> &[JournalEvent] {
    match events.split_last() {
        Some((JournalEvent::RetryCheckpoint { .. }, rest)) => rest,
        _ => events,
    }
}

/// The rows before what ended a run: a stop, with the action or the retry timer
/// it gave up, or a step that failed by itself. No step replays those.
pub(super) fn settled_rows(events: &[JournalEvent]) -> &[JournalEvent] {
    let mut rows = without_unused_checkpoint(events);
    if let Some((JournalEvent::RunCancelled { .. } | JournalEvent::RunKilled { .. }, rest)) =
        rows.split_last()
    {
        rows = rest;
    }
    match rows {
        [rest @ .., JournalEvent::ActionAbandoned { .. }]
        | [
            rest @ ..,
            JournalEvent::StepStarted { .. },
            JournalEvent::RunFailedEvent { .. },
        ]
        | [
            rest @ ..,
            JournalEvent::StepStarted { .. },
            JournalEvent::StepFailed { .. },
            JournalEvent::RunFailedEvent { .. },
        ]
        | [
            rest @ ..,
            JournalEvent::ActionFailedEvent { .. },
            JournalEvent::RetryTimerScheduled { .. },
        ] => rest,
        _ => rows,
    }
}

/// The counters a resumed attempt inherits must follow from the same rows.
fn validate_accounting(
    checkpoint: &RunCheckpointV1,
    origin: Option<u64>,
    at: Accounts<'_>,
) -> RuntimeResult<()> {
    let collect = crate::primitives::collect::CollectStates::from_checkpoint_v1(
        checkpoint.collect_states.clone(),
    )
    .map_err(|_| checkpoint_mismatch())?;
    if checkpoint.run_started_millis != origin
        || checkpoint.journal_bytes_written != at.bytes.total()?
        || collect != *at.collect.states()?
    {
        return Err(checkpoint_mismatch());
    }
    Ok(())
}

fn rewind_point(
    attempt: u16,
    step: vb_core::StepIdx,
    checkpoint: RunCheckpointV1,
) -> RetryRewindPoint {
    RetryRewindPoint {
        attempt,
        step,
        frame: checkpoint.frame,
        store: checkpoint.value_store,
        action_attempts: checkpoint.action_attempts,
    }
}

fn checkpoint_mismatch() -> RuntimeError {
    RuntimeError::RecoveryCannotResume {
        reason: String::from("retry_checkpoint_mismatch"),
    }
}
