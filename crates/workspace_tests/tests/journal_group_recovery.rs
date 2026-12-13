#![forbid(unsafe_code)]
//! MASTER §36 recovery across drop/reopen: INV-029 group commit, INV-032 slot taint.

use tempfile::TempDir;
use vb_core::value::{SlotValue, Taint};
use vb_core::{RunFrame, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_storage::recovery::hydrate_run_frame;
use vb_storage::{
    EventSeq, FjallJournal, JournalEvent, JournalWriterFlushReport, JournalWriterQueue,
    RunSnapshot, StorageLimits, write_snapshot,
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn digest() -> WorkflowDigest {
    WorkflowDigest::from_bytes([1; 32])
}

fn accepted(run: RunId, seq: u64) -> JournalEvent {
    JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(seq),
        workflow: digest(),
    }
}

fn step_started(run: RunId, seq: u64) -> JournalEvent {
    JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(0),
        attempt: 1,
    }
}

fn step_succeeded(run: RunId, seq: u64) -> JournalEvent {
    JournalEvent::StepSucceeded {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(0),
        output: SlotIdx::new(0),
    }
}

/// Encodes slots and taint exactly as snapshot hydration decodes them.
fn snapshot_of(
    run: RunId,
    seq: u64,
    entries: &[(SlotIdx, SlotValue, Taint)],
) -> Result<RunSnapshot, postcard::Error> {
    let bytes = postcard::to_allocvec(&entries.to_vec())?;
    Ok(RunSnapshot {
        run,
        seq: EventSeq::new(seq),
        workflow: digest(),
        slots: bytes.clone(),
        taint: bytes,
    })
}

/// Loads snapshot `seq`, takes the journal tail after it, and hydrates a frame.
fn hydrate_from_journal(journal: &FjallJournal, run: RunId, seq: u64) -> TestResult<RunFrame> {
    let snapshot = journal
        .snapshot(run, EventSeq::new(seq))?
        .ok_or("snapshot must be persisted")?;
    let tail: Vec<JournalEvent> = journal
        .events_for_run(run)?
        .into_iter()
        .filter(|event| event.seq().get() > seq)
        .collect();
    hydrate_run_frame(&snapshot, &tail, run).map_err(|e| format!("{e:?}").into())
}

#[test]
fn journaled_group_commit_replays_per_run_after_drop_and_reopen() -> TestResult {
    let dir = TempDir::new()?;
    let run_a = RunId::new(0xA1);
    let run_b = RunId::new(0xB2);
    let expected_a = vec![
        accepted(run_a, 0),
        step_started(run_a, 1),
        step_succeeded(run_a, 2),
    ];
    let expected_b = vec![accepted(run_b, 0), step_started(run_b, 1)];

    {
        let queue = JournalWriterQueue::new(16, 8, StorageLimits::DEFAULT)?;
        let journal = FjallJournal::open(dir.path(), None)?;
        queue.enqueue_journaled_batch(vec![
            accepted(run_a, 0),
            step_started(run_a, 1),
            accepted(run_b, 0),
        ])?;
        queue.enqueue_journaled(step_succeeded(run_a, 2))?;
        let first = JournalWriterFlushReport { drained: 4, written: 4 };
        assert_eq!(queue.drain_all(&journal)?, first);
        queue.enqueue_journaled_batch(vec![step_started(run_b, 1)])?;
        let second = JournalWriterFlushReport { drained: 1, written: 1 };
        assert_eq!(queue.shutdown(&journal)?, second);
    }

    let reopened = FjallJournal::open(dir.path(), None)?;
    assert_eq!(
        reopened.events_for_run(run_a)?,
        expected_a,
        "run A group-committed events must replay in order after reopen"
    );
    assert_eq!(
        reopened.events_for_run(run_b)?,
        expected_b,
        "run B group-committed events must replay in order after reopen"
    );
    Ok(())
}

#[test]
fn snapshot_slot_taint_survives_persist_and_reopen() -> TestResult {
    let dir = TempDir::new()?;
    let run = RunId::new(0xC3);

    {
        let queue = JournalWriterQueue::new(16, 8, StorageLimits::DEFAULT)?;
        let journal = FjallJournal::open(dir.path(), None)?;
        queue.enqueue_journaled_batch(vec![accepted(run, 0), step_started(run, 1)])?;
        queue.enqueue_journaled(step_succeeded(run, 2))?;
        queue.drain_all(&journal)?;
        let snapshot = snapshot_of(
            run,
            0,
            &[
                (SlotIdx::new(0), SlotValue::I64(7), Taint::Clean),
                (SlotIdx::new(1), SlotValue::I64(9), Taint::Secret),
                (SlotIdx::new(2), SlotValue::I64(11), Taint::DerivedFromSecret),
            ],
        )?;
        write_snapshot(&journal, &snapshot)?;
    }

    let reopened = FjallJournal::open(dir.path(), None)?;
    let frame = hydrate_from_journal(&reopened, run, 0)?;
    assert_eq!(frame.read_taint(SlotIdx::new(0))?, Taint::Clean);
    assert_eq!(frame.read_taint(SlotIdx::new(1))?, Taint::Secret);
    assert_eq!(frame.read_taint(SlotIdx::new(2))?, Taint::DerivedFromSecret);
    assert_eq!(
        frame.initialized_slots()?.len(),
        3,
        "all three snapshot slots must hydrate after reopen"
    );
    Ok(())
}

#[test]
fn snapshot_slot_taint_survives_two_persist_cycles() -> TestResult {
    let dir = TempDir::new()?;
    let run = RunId::new(0xD4);

    {
        let queue = JournalWriterQueue::new(16, 8, StorageLimits::DEFAULT)?;
        let journal = FjallJournal::open(dir.path(), None)?;
        queue.enqueue_journaled_batch(vec![accepted(run, 0), step_started(run, 1)])?;
        queue.enqueue_journaled(step_succeeded(run, 2))?;
        queue.drain_all(&journal)?;
        let snapshot = snapshot_of(
            run,
            0,
            &[
                (SlotIdx::new(0), SlotValue::I64(1), Taint::Secret),
                (SlotIdx::new(1), SlotValue::I64(2), Taint::Clean),
            ],
        )?;
        write_snapshot(&journal, &snapshot)?;
    }

    // Cycle two: hydrate from the persisted snapshot after reopen, append a
    // fresh step attempt, then persist the carried slots at seq 2.
    {
        let journal = FjallJournal::open(dir.path(), None)?;
        let frame = hydrate_from_journal(&journal, run, 0)?;
        let carried = frame.initialized_slots()?;
        let queue = JournalWriterQueue::new(16, 8, StorageLimits::DEFAULT)?;
        queue.enqueue_journaled_batch(vec![step_started(run, 3), step_succeeded(run, 4)])?;
        queue.shutdown(&journal)?;
        let snapshot = snapshot_of(run, 2, &carried)?;
        write_snapshot(&journal, &snapshot)?;
    }

    let reopened = FjallJournal::open(dir.path(), None)?;
    let frame = hydrate_from_journal(&reopened, run, 2)?;
    assert_eq!(frame.read_taint(SlotIdx::new(0))?, Taint::Secret);
    assert_eq!(frame.read_taint(SlotIdx::new(1))?, Taint::Clean);
    Ok(())
}
