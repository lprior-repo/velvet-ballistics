#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_core::{RunId, SlotIdx, SlotValue, StepIdx, WorkflowDigest};
use vb_storage::recovery::{
    ActionReplayTracker, RunSnapshot, hydrate_run_frame, load_snapshot, recover_full_journal,
    recover_raw_runtime_frame_seed, recover_raw_runtime_frame_seed_from_events,
    recover_runtime_frame_seed, recover_runtime_frame_seed_from_events, recover_snapshot_plus_tail,
    summarize_recovery_events,
};
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn run() -> RunId {
    RunId::new(9_101)
}

fn digest() -> WorkflowDigest {
    WorkflowDigest::from_bytes([1; 32])
}

fn debug_err<T, E: std::fmt::Debug>(result: Result<T, E>) -> TestResult<T> {
    result.map_err(|error| Box::<dyn std::error::Error>::from(format!("{error:?}")))
}

fn encoded(value: SlotValue) -> TestResult<Vec<u8>> {
    Ok(postcard::to_allocvec(&value)?)
}

fn journal() -> TestResult<Vec<JournalEvent>> {
    Ok(vec![
        JournalEvent::RunAccepted {
            run: run(),
            seq: EventSeq::new(0),
            workflow: digest(),
        },
        JournalEvent::StepStarted {
            run: run(),
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run: run(),
            seq: EventSeq::new(2),
            slot: SlotIdx::new(0),
            value: Some(encoded(SlotValue::I64(42))?),
            extra: None,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run: run(),
            seq: EventSeq::new(3),
            step: StepIdx::new(0),
            output: SlotIdx::new(0),
        },
        JournalEvent::StepStarted {
            run: run(),
            seq: EventSeq::new(4),
            step: StepIdx::new(1),
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run: run(),
            seq: EventSeq::new(5),
            slot: SlotIdx::new(1),
            value: Some(encoded(SlotValue::I64(7))?),
            extra: None,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run: run(),
            seq: EventSeq::new(6),
            step: StepIdx::new(1),
            output: SlotIdx::new(1),
        },
        JournalEvent::RunFinished {
            run: run(),
            seq: EventSeq::new(7),
            result: SlotIdx::new(1),
            attempt: 1,
        },
    ])
}

fn snapshot_at(seq: u64) -> TestResult<RunSnapshot> {
    let mut slots = Vec::new();
    if seq >= 2 {
        slots.push((SlotIdx::ZERO, SlotValue::I64(42), vb_core::Taint::Secret));
    }
    if seq >= 5 {
        slots.push((SlotIdx::new(1), SlotValue::I64(7), vb_core::Taint::Secret));
    }
    let bytes = postcard::to_allocvec(&slots)?;
    Ok(RunSnapshot {
        run: run(),
        seq: EventSeq::new(seq),
        workflow: digest(),
        slots: bytes.clone(),
        taint: bytes,
    })
}

#[test]
fn snapshot_tail_replay_equals_full_journal_suffix_at_every_cut() -> TestResult {
    let events = journal()?;
    summarize_recovery_events(&events)?;

    for cut in 0..events.len() {
        let watermark = u64::try_from(cut)?;
        let tail = events
            .get(cut.checked_add(1).ok_or("cut overflow")?..)
            .ok_or("tail slice must start inside the journal")?;
        let replayed = recover_snapshot_plus_tail(
            &snapshot_at(watermark)?,
            tail,
            &mut ActionReplayTracker::new(),
            &[],
        )?;
        try_assert_eq!(
            replayed.as_slice(),
            tail,
            "snapshot cut at seq {watermark} must replay exactly the journal suffix"
        )?;
    }
    Ok(())
}

#[test]
fn snapshot_tail_starting_past_watermark_gap_fails_closed() -> TestResult {
    let events = journal()?;
    let gapped = events.get(3..).ok_or("gapped tail slice must exist")?;
    let result = recover_snapshot_plus_tail(
        &snapshot_at(1)?,
        gapped,
        &mut ActionReplayTracker::new(),
        &[],
    );
    ensure!(
        result.is_err(),
        "tail starting at seq 3 after snapshot seq 1 must be rejected"
    )?;
    Ok(())
}

#[test]
fn fjall_reopened_snapshot_cut_plus_tail_rebuilds_full_journal_frame_seeds() -> TestResult {
    let events = journal()?;
    for cut in 0..events.len() {
        let watermark = u64::try_from(cut)?;
        let snapshot = snapshot_at(watermark)?;
        let directory = tempfile::tempdir()?;
        {
            let writer = debug_err(FjallJournal::open(directory.path(), None))?;
            debug_err(writer.append_strict_batch(&events))?;
            debug_err(writer.put_snapshot(&snapshot))?;
            debug_err(writer.persist_strict())?;
        }

        let reopened = debug_err(FjallJournal::open(directory.path(), None))?;
        let full = debug_err(recover_full_journal(
            &reopened,
            run(),
            &mut ActionReplayTracker::new(),
            &[],
            &[],
        ))?;
        try_assert_eq!(full, events, "reopened full recovery at cut {watermark}")?;
        let full_raw = debug_err(recover_raw_runtime_frame_seed(&reopened, run()))?;
        try_assert_eq!(full_raw.slots.len(), 2)?;

        let loaded = debug_err(load_snapshot(&reopened, run(), EventSeq::new(watermark)))?;
        try_assert_eq!(loaded, snapshot, "reopened snapshot at cut {watermark}")?;
        let tail = debug_err(reopened.events_for_run(run()))?;
        let expected_tail = full
            .get(cut.checked_add(1).ok_or("cut overflow")?..)
            .ok_or("tail must start inside the journal")?;
        try_assert_eq!(
            tail.as_slice(),
            expected_tail,
            "reopened tail at cut {watermark}"
        )?;
        let replayed = debug_err(recover_snapshot_plus_tail(
            &loaded,
            &tail,
            &mut ActionReplayTracker::new(),
            &[],
        ))?;
        try_assert_eq!(replayed.as_slice(), expected_tail)?;

        // Hydrated slots alone cannot detect lost step counts or terminal classification.
        let mut combined = events.get(..=cut).ok_or("missing journal prefix")?.to_vec();
        combined.extend_from_slice(&replayed);
        try_assert_eq!(
            debug_err(recover_raw_runtime_frame_seed_from_events(&combined))?,
            full_raw,
            "raw frame seed after cut {watermark}"
        )?;
        try_assert_eq!(
            debug_err(recover_runtime_frame_seed_from_events(&combined))?,
            debug_err(recover_runtime_frame_seed(&reopened, run()))?,
            "product frame seed after cut {watermark}"
        )?;

        if watermark < 6 {
            let frame = hydrate_run_frame(&loaded, &replayed, run())?;
            for entry in &full_raw.slots {
                try_assert_eq!(frame.read_slot(entry.slot)?, &entry.value)?;
                try_assert_eq!(frame.read_taint(entry.slot)?, entry.taint)?;
            }
        } else {
            ensure!(matches!(
                hydrate_run_frame(&loaded, &replayed, run()),
                Err(vb_storage::recovery::RecoveryError::ReplayDivergence { .. })
            ))?;
        }
    }
    Ok(())
}
