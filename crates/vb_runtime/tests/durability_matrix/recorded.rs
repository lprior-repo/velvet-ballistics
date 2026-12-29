use super::{DURABILITY_MATRIX, RuntimeJournalEvent as Event, StepIdx};
use proptest::test_runner::{TestCaseError, TestCaseResult};
use std::sync::Arc;
use vb_runtime::journal::{RuntimeJournal, StorageRuntimeJournal};
use vb_storage::{EventSeq, FjallJournal, RecordKind};

// Never borrow a write or a success from setup or the following Finish.
fn step_events(step: StepIdx, events: &[Event]) -> Result<&[Event], TestCaseError> {
    let start = events
        .iter()
        .position(|event| matches!(event, Event::StepStarted { step: id, .. } if *id == step))
        .ok_or_else(|| TestCaseError::fail(format!("missing start for {step:?}")))?;
    let tail = events
        .get(start..)
        .ok_or_else(|| TestCaseError::fail(format!("invalid start for {step:?}")))?;
    let end = tail
        .iter()
        .enumerate()
        .skip(1)
        .find_map(|(i, event)| matches!(event, Event::StepStarted { .. }).then_some(i))
        .unwrap_or(tail.len());
    tail.get(..end)
        .ok_or_else(|| TestCaseError::fail(format!("invalid end for {step:?}")))
}

fn record_kinds(events: &[Event]) -> Result<Vec<RecordKind>, TestCaseError> {
    let dir = tempfile::tempdir()?;
    let journal = StorageRuntimeJournal::journaled(Arc::new(FjallJournal::open(dir.path(), None)?));
    events
        .iter()
        .enumerate()
        .map(|(i, event)| {
            let seq = EventSeq::new(u64::try_from(i)?);
            Ok(journal
                .convert_to_storage_event(event.clone(), seq)?
                .record_kind())
        })
        .collect()
}

pub(super) fn check_step(primitive: &str, step: StepIdx, events: &[Event]) -> TestCaseResult {
    let row = DURABILITY_MATRIX
        .iter()
        .find(|row| row.primitive == primitive)
        .ok_or_else(|| TestCaseError::fail(format!("missing matrix row for {primitive}")))?;
    let observed = step_events(step, events)?;
    for event in observed {
        if let Event::StepSucceeded { step: id, .. } = event {
            proptest::prop_assert_eq!(*id, step);
        }
    }
    let kinds = record_kinds(observed)?;
    if kinds != row.journal_events {
        return Err(TestCaseError::fail(format!(
            "{primitive} trace mismatch: observed {kinds:?}, expected {:?}",
            row.journal_events
        )));
    }
    Ok(())
}
