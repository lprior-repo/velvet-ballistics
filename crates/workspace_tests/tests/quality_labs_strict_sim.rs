#![forbid(unsafe_code)]
//! Differential strict-simulated suite (§76.11 `strict-simulated`).
//!
//! Left (strict): every event is made durable with `append_strict`, the
//! writer is dropped, and a fresh handle reopens the Fjall journal.
//! Right (simulated): the same events kept in an in-memory vector.
//!
//! Strict recovery must surface exactly the simulated events, and the recovered
//! frame seeds must equal those derived from the simulated events, at the full
//! journal and at every strict prefix cut.

use vb_core::{RunId, SlotIdx, SlotValue, StepIdx, WorkflowDigest};
use vb_storage::recovery::{
    ActionReplayTracker, RecoveryFrameSeed, RecoveryFrameSeedProduct, recover_full_journal,
    recover_raw_runtime_frame_seed, recover_raw_runtime_frame_seed_from_events,
    recover_runtime_frame_seed, recover_runtime_frame_seed_from_events,
};
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn run() -> RunId {
    RunId::new(9_202)
}

fn digest() -> WorkflowDigest {
    WorkflowDigest::from_bytes([2; 32])
}

fn debug_err<T, E: std::fmt::Debug>(result: Result<T, E>) -> TestResult<T> {
    result.map_err(|error| Box::<dyn std::error::Error>::from(format!("{error:?}")))
}

fn encoded(value: SlotValue) -> TestResult<Vec<u8>> {
    Ok(postcard::to_allocvec(&value)?)
}

/// Simulated journal: the authoritative in-memory event sequence.
fn simulated() -> TestResult<Vec<JournalEvent>> {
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
            value: Some(encoded(SlotValue::I64(11))?),
            extra: None,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run: run(),
            seq: EventSeq::new(3),
            step: StepIdx::new(0),
            output: SlotIdx::new(0),
        },
        JournalEvent::RunFinished {
            run: run(),
            seq: EventSeq::new(4),
            result: SlotIdx::new(0),
            attempt: 1,
        },
    ])
}

/// Makes `events` durable one event at a time on the strict path, drops the
/// writer, and reopens the journal on a fresh handle.
fn strict_round_trip(events: &[JournalEvent]) -> TestResult<Vec<JournalEvent>> {
    let directory = tempfile::tempdir()?;
    {
        let writer = debug_err(FjallJournal::open(directory.path(), None))?;
        for event in events {
            debug_err(writer.append_strict(event))?;
        }
    }
    let reopened = debug_err(FjallJournal::open(directory.path(), None))?;
    debug_err(reopened.events_for_run(run()))
}

#[test]
fn strict_reopened_events_equal_simulated_events_at_every_prefix() -> TestResult {
    let events = simulated()?;
    for cut in 0..=events.len() {
        let prefix = events
            .get(..cut)
            .ok_or("prefix must end inside the simulated journal")?;
        let strict = strict_round_trip(prefix)?;
        assert_eq!(
            strict.as_slice(),
            prefix,
            "strict reopen must surface exactly the simulated prefix of length {cut}"
        );
    }
    Ok(())
}

#[test]
fn strict_reopened_recovery_equals_simulated_recovery_at_full_journal() -> TestResult {
    let events = simulated()?;
    let directory = tempfile::tempdir()?;
    {
        let writer = debug_err(FjallJournal::open(directory.path(), None))?;
        for event in &events {
            debug_err(writer.append_strict(event))?;
        }
    }
    let reopened = debug_err(FjallJournal::open(directory.path(), None))?;
    let strict_full = debug_err(recover_full_journal(
        &reopened,
        run(),
        &mut ActionReplayTracker::new(),
        &[],
        &[],
    ))?;
    assert_eq!(
        strict_full, events,
        "strict full recovery must equal simulated journal"
    );

    let strict_raw: RecoveryFrameSeed =
        debug_err(recover_raw_runtime_frame_seed(&reopened, run()))?;
    let simulated_raw = debug_err(recover_raw_runtime_frame_seed_from_events(&events))?;
    assert_eq!(
        strict_raw, simulated_raw,
        "raw frame seed must match simulation"
    );

    let strict_product: RecoveryFrameSeedProduct =
        debug_err(recover_runtime_frame_seed(&reopened, run()))?;
    let simulated_product = debug_err(recover_runtime_frame_seed_from_events(&events))?;
    assert_eq!(
        strict_product, simulated_product,
        "product frame seed must match simulation"
    );
    Ok(())
}

#[test]
fn strict_prefix_recovery_equals_simulated_prefix_recovery_at_every_cut() -> TestResult {
    let events = simulated()?;
    for cut in 1..=events.len() {
        let prefix = events
            .get(..cut)
            .ok_or("prefix must end inside the simulated journal")?;
        let strict = strict_round_trip(prefix)?;
        let seed = debug_err(recover_raw_runtime_frame_seed_from_events(&strict))?;
        assert_eq!(seed.summary.run, run());
        assert_eq!(seed.summary.workflow, Some(digest()));
        assert_eq!(
            seed.summary.last_seq,
            EventSeq::new(u64::try_from(cut.checked_sub(1).ok_or("empty prefix")?)?)
        );
        assert_eq!(seed.summary.steps_started, u64::from(cut >= 2));
        assert_eq!(seed.summary.steps_succeeded, u64::from(cut >= 4));
        assert_eq!(seed.slots.len(), usize::from(cut >= 3));
        if cut >= 3 {
            let slot = seed.slots.first().ok_or("lost the simulated slot write")?;
            assert_eq!(
                (slot.slot, slot.value, slot.taint),
                (SlotIdx::ZERO, SlotValue::I64(11), vb_core::Taint::Secret)
            );
        }
    }
    Ok(())
}
