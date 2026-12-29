// `specs/tla/JournalCursor.tla`, path by path, on a shard over each kind of journal.
use std::cell::Cell;
use std::num::{NonZeroU16, NonZeroUsize};
use std::sync::Arc;

use vb_storage::{
    EventSeq, FjallJournal, JournalError, JournalEvent, JournalWriterQueue, RunInputBinding,
    RunInputsRecord, RunPolicyPin, StorageLimits,
};

use super::*;
use crate::RuntimeResult;
use crate::journal::{
    QueuedStorageRuntimeJournal, RuntimeJournal, StorageRuntimeJournal, VolatileRuntimeJournal,
};
use crate::runtime::Runtime;
use crate::runtime::tlc_paths::{Check, replay};
use crate::shard::types::RuntimeState;

/// The journal under test, and how the rows that it took can be read.
enum Kind {
    Memory(Arc<VolatileRuntimeJournal>),
    Queue(Arc<JournalWriterQueue>),
    File,
}

struct Server<'a> {
    db: &'a Arc<FjallJournal>,
    run: RunId,
    kind: Kind,
    journal: SharedRuntimeJournal,
    shard: Shard,
    /// The rows that this shard wrote for commands.
    charged: Vec<usize>,
    admitted: bool,
}

/// A row that says nothing of its attempt, so the journal has to add it.
fn row(run: RunId) -> RuntimeJournalEvent {
    RuntimeJournalEvent::WaitResolved {
        run,
        step: StepIdx::ZERO,
    }
}

/// The two rows of an admission and the inputs that go with them.
fn admission(run: RunId) -> Check<([RuntimeJournalEvent; 2], RunInputsRecord)> {
    let workflow = wait_workflow().ok_or("workflow")?;
    let admission = crate::admission::RunAdmission::with_budget(
        workflow.digest(),
        run,
        CapabilitySet::empty(),
        vb_core::RuntimePolicy::Strict,
        journal_bytes_budget(u64::MAX),
    );
    let artifact = admission.artifact_digest();
    let inputs = RunInputsRecord::new(run, artifact, workflow.digest(), &workflow, Box::default())?;
    let admission = admission
        .with_input_digest(RunInputBinding::Digest(inputs.input_digest()))
        .with_policy_pin(RunPolicyPin::Pinned(artifact));
    let submitted = RuntimeJournalEvent::RunSubmitted {
        run,
        workflow: workflow.digest(),
    };
    Ok((
        [submitted, RuntimeJournalEvent::RunAdmission { admission }],
        inputs,
    ))
}

fn shard(journal: &SharedRuntimeJournal, run: RunId) -> Check<Shard> {
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
    let workflow = wait_workflow().ok_or("workflow")?;
    let mut state = crate::shard::helpers::make_run_state(workflow, run).ok_or("run state")?;
    state.admission = Some(crate::admission::RunAdmission::with_budget(
        state.workflow.digest(),
        run,
        CapabilitySet::empty(),
        vb_core::RuntimePolicy::Relaxed,
        journal_bytes_budget(u64::MAX),
    ));
    shard.admit_run_state(run, state, RuntimeState::Running)?;
    Ok(shard)
}

fn queued(db: &Arc<FjallJournal>) -> Check<(Kind, SharedRuntimeJournal)> {
    let queue = Arc::new(JournalWriterQueue::new(4, 1, StorageLimits::DEFAULT)?);
    let journal = QueuedStorageRuntimeJournal::shared_journaled(db.clone(), queue.clone());
    Ok((Kind::Queue(queue), journal))
}

fn open<'a>(db: &'a Arc<FjallJournal>, run: RunId, kind: &str) -> Check<Server<'a>> {
    let four = NonZeroUsize::new(4).ok_or("capacity")?;
    let (kind, journal): (Kind, SharedRuntimeJournal) = match kind {
        "memory" => {
            let memory = Arc::new(VolatileRuntimeJournal::with_capacity(four));
            (Kind::Memory(memory.clone()), memory)
        }
        "queued" => queued(db)?,
        "journaled" => (
            Kind::File,
            StorageRuntimeJournal::shared_journaled(db.clone()),
        ),
        "strict" => (Kind::File, StorageRuntimeJournal::shared_strict(db.clone())),
        other => return Err(format!("journal {other}").into()),
    };
    Ok(Server {
        db,
        run,
        shard: shard(&journal, run)?,
        kind,
        journal,
        charged: Vec::new(),
        admitted: false,
    })
}

/// The attempt and the size of each stored row, which have to follow each other without a gap.
fn stored(server: &Server<'_>, events: &[JournalEvent]) -> Check<Vec<(u16, u64)>> {
    let priced = events.iter().zip(0_u64..).map(|(event, at)| {
        let attempt = match event {
            JournalEvent::WaitResolvedEvent {
                attempt,
                step: StepIdx::ZERO,
                ..
            } => *attempt,
            JournalEvent::RunAccepted { .. } | JournalEvent::RunAdmissionBudget { .. }
                if server.admitted && at < 2 =>
            {
                1
            }
            other => return Err(format!("row {other:?}").into()),
        };
        check_assert_eq!((event.run_id(), event.seq().get()), (server.run, at));
        Ok((attempt, crate::journal::storage_event_bytes(event)?))
    });
    priced.collect()
}

/// The attempt of every row that the journal holds, and what each of them costs.
fn rows(server: &Server<'_>) -> Check<Vec<(u16, u64)>> {
    let run = server.run;
    let on_disk = server.db.events_for_run_full(run)?;
    match &server.kind {
        Kind::Memory(memory) => {
            memory.probe()?;
            let events = memory.snapshot()?;
            let admitted = usize::from(server.admitted) * 2;
            check_assert_eq!(events.get(..admitted), Some(&admission(run)?.0[..admitted]));
            check_condition!(events[admitted..].iter().all(|event| *event == row(run)));
            check_assert_eq!(on_disk, []);
            let journal = server.journal.as_ref();
            let priced = (0_u64..).take(events.len()).map(|seq| {
                let seq = EventSeq::new(seq);
                Ok((
                    1,
                    crate::journal::charged_batch_bytes(journal, &[row(run)], seq)?,
                ))
            });
            priced.collect()
        }
        Kind::Queue(queue) => {
            let waiting = queue.pending_events()?;
            let last = waiting.last().map(JournalEvent::seq);
            check_assert_eq!(server.journal.pending_high_water_for_run(run)?, last);
            check_assert_eq!(server.journal.batch_room()?, Some(4 - waiting.len()));
            stored(server, &[on_disk, waiting].concat())
        }
        Kind::File => {
            check_assert_eq!(server.db.run_inputs(run)?.is_some(), server.admitted);
            stored(server, &on_disk)
        }
    }
}

/// One row of a command. `None` when the budget has no room for it.
fn command(shard: &mut Shard, run: RunId, room: u64) -> RuntimeResult<Option<()>> {
    if let Some(state) = shard.run_state_get_mut(run)
        && let Some(admission) = state.admission.take()
    {
        let limit = state.journal_bytes_written.saturating_add(room);
        state.admission = Some(admission.with_attached_budget(journal_bytes_budget(limit)));
    }
    let over = shard.append_command_journal_events(run, [row(run)])?;
    Ok((!over).then_some(()))
}

/// Tells a new shard the place and the attempt that recovery reads from the disk.
fn seed(server: &mut Server<'_>) -> RuntimeResult<()> {
    let run = server.run;
    let events = server.db.events_for_run_full(run)?;
    let attempt = crate::recovery::current_run_attempt(&events);
    let attempt = NonZeroU16::new(attempt).ok_or(RuntimeError::RunNotFound)?;
    server
        .shard
        .seed_journal_sequence(run, Runtime::place_behind(&events)?)?;
    server.shard.publish_journal_attempt(run, attempt);
    Ok(())
}

fn serve(shard: &mut Shard, run: RunId, op: &str) -> RuntimeResult<Option<()>> {
    let other = RunId::new(u64::MAX - 1);
    let second = NonZeroU16::new(2).unwrap_or(NonZeroU16::MIN);
    match op {
        "one" => shard.append_journal_event(row(run)),
        "two" => shard.append_journal_event_batch(&[row(run), row(run)]),
        "pair" => shard.append_journal_events_atomically([row(run), row(run)]),
        "mixed" => shard.append_journal_event_batch(&[row(run), row(other)]),
        "record" => shard.record_command_journal_events(run, [row(run), row(run)]),
        "command" => return command(shard, run, u64::MAX),
        "command-over" => return command(shard, run, 1),

        "attempt" => {
            shard.publish_journal_attempt(run, second);
            Ok(())
        }
        _ => Err(RuntimeError::RunNotFound),
    }
    .map(Some)
}

fn reply(result: RuntimeResult<Option<()>>) -> Check<&'static str> {
    Ok(match result {
        Ok(Some(())) => "Ok",
        Ok(None) => "Over",
        Err(RuntimeError::JournalFull { .. }) => "Full",
        Err(RuntimeError::UnsupportedOperation {
            operation: "mixed_run_journal_batch",
        }) => "Mixed",
        Err(RuntimeError::StorageJournalAppend { source }) => match source.as_ref() {
            JournalError::QueueFull => "Full",
            JournalError::DuplicateEvent { .. } => "Duplicate",
            other => return Err(other.to_string().into()),
        },
        Err(error) => return Err(error.into()),
    })
}

fn step<'a>(mut server: Server<'a>, op: &str) -> Check<(Server<'a>, String)> {
    let run = server.run;
    let before = rows(&server)?.len();
    let reply = match op {
        "memory" | "queued" | "journaled" | "strict" => {
            server = open(server.db, run, op)?;
            "Ok"
        }
        "seed" => reply(seed(&mut server).map(Some))?,
        "flush" => {
            server.journal.write_out_queued()?;
            "Ok"
        }
        "restart" => {
            // The queue dies with its server.
            if matches!(server.kind, Kind::Queue(_)) {
                (server.kind, server.journal) = queued(server.db)?;
                server.admitted &= server.db.run_inputs(run)?.is_some();
            }
            server.shard = shard(&server.journal, run)?;
            server.charged.clear();
            "Ok"
        }
        "admit" => {
            let (events, inputs) = admission(run)?;
            let shard = &mut server.shard;
            let reply = reply(
                shard
                    .append_admission_journal_event_batch(&events, inputs)
                    .map(Some),
            )?;
            server.admitted = true;
            reply
        }
        _ => reply(serve(&mut server.shard, run, op))?,
    };
    let rows = rows(&server)?;
    if matches!(op, "command" | "record") {
        server.charged.extend(before..rows.len());
    }
    let state = server.shard.run_state_get(run).ok_or("no run")?;
    let paid = server.charged.iter().map(|at| rows[*at].1).sum::<u64>();
    check_assert_eq!(state.journal_bytes_written, paid);
    let attempts: String = rows
        .iter()
        .map(|(attempt, _)| attempt.to_string())
        .collect();
    let cursor = server.shard.journal_sequence_for(run).get();
    let safe = match server.db.unsynced_bytes()? {
        0 => "synced",
        _ => "loose",
    };
    let charged = server.charged.len();
    let seen = format!("{reply}|{attempts}|{cursor}|{charged}|{safe}");
    Ok((server, seen))
}

#[test]
fn journal_cursor_replays_every_tlc_path() -> Check {
    // The model has no observation for the journal that a path starts with.
    let begun =
        ["memory", "queued", "journaled", "strict"].map(|kind| format!("{kind}|Ok||0|0|synced\n"));
    let rows = begun.concat() + include_str!("../../../tests/fixtures/journal_cursor.txt");
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let run = Cell::new(1);
    let start = || {
        // What the paths before this one left behind is none of this one's rows.
        db.persist_strict()?;
        open(&db, RunId::new(run.replace(run.get() + 1)), "memory")
    };
    check_assert_eq!(replay(&rows, start, step)?, 3710);
    Ok(())
}
