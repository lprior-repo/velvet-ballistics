use std::sync::Arc;

use vb_core::{RuntimePolicy, SlotIdx, SlotValue, Taint};
use vb_runtime::RuntimeError;
use vb_storage::{DecodedSlotWrittenExtra, FjallJournal, JournalEvent};

use super::support::runtime;
use crate::support::{RUN, TestResult, nested_source, prepare};

const MARKER_PREFIX: &[u8] = b"VBCF\x01";

#[derive(Debug, Clone, Copy)]
enum FinishCorruption {
    WrongCollector,
    PaginationBytes,
    TrailingBytes,
    StrippedMarker,
    NoExtra,
}

impl FinishCorruption {
    fn expected_error(self) -> &'static str {
        match self {
            Self::WrongCollector => "Collect finalization marker names a different collector",
            Self::PaginationBytes => {
                "Collect finish carries pagination extra instead of finalization marker"
            }
            Self::TrailingBytes => "Collect finalization marker decode failed",
            Self::StrippedMarker => "Collect finish lacks finalization marker",
            // Replay rejects a finish write without any envelope before the binding runs.
            Self::NoExtra => "missing captured taint",
        }
    }
}

fn marker_of(extra: &[u8]) -> TestResult<Option<(Taint, Vec<u8>)>> {
    let Ok(DecodedSlotWrittenExtra::Envelope(envelope)) =
        vb_storage::decode_slot_written_extra(extra)
    else {
        return Ok(None);
    };
    Ok(envelope
        .frame_extra
        .filter(|frame| frame.starts_with(MARKER_PREFIX))
        .map(|frame| (envelope.taint, frame)))
}

fn mutate_finish_marker(
    events: &mut [JournalEvent],
    corruption: FinishCorruption,
) -> TestResult<bool> {
    for event in events {
        let JournalEvent::SlotWrittenEvent { slot, extra, .. } = event else {
            continue;
        };
        let Some(bytes) = extra.as_deref() else {
            continue;
        };
        let Some((taint, frame)) = marker_of(bytes)? else {
            continue;
        };
        let payload = frame.get(MARKER_PREFIX.len()..).ok_or("marker prefix")?;
        let collector = postcard::from_bytes::<SlotIdx>(payload)?;
        let replacement = match corruption {
            FinishCorruption::WrongCollector => {
                let other = collector.get().checked_add(1).ok_or("slot overflow")?;
                let mut forged = MARKER_PREFIX.to_vec();
                forged.extend(postcard::to_allocvec(&SlotIdx::new(other))?);
                Some(forged)
            }
            FinishCorruption::PaginationBytes => Some(postcard::to_allocvec(
                &vb_runtime::primitives::collect::CollectPaginationState {
                    run_id: RUN,
                    collector_slot: *slot,
                    source: vb_core::ListId::new(77),
                    current_page: vb_core::ListId::new(78),
                    cursor: 1,
                    page_size: 1,
                    item_count: 1,
                    limit: 1,
                    time_limit_ms: None,
                    start_millis: 0,
                },
            )?),
            FinishCorruption::TrailingBytes => {
                let mut forged = frame.clone();
                forged.push(0);
                Some(forged)
            }
            FinishCorruption::StrippedMarker => None,
            FinishCorruption::NoExtra => {
                *extra = None;
                return Ok(true);
            }
        };
        *extra = Some(
            vb_storage::encode_slot_written_extra(taint, replacement)
                .map_err(|error| format!("extra encode: {error:?}"))?,
        );
        return Ok(true);
    }
    Ok(false)
}

fn has_finish_marker(events: &[JournalEvent]) -> bool {
    events.iter().any(|event| {
        matches!(event, JournalEvent::SlotWrittenEvent { extra: Some(bytes), .. }
            if matches!(marker_of(bytes), Ok(Some(_))))
    })
}

#[test]
fn cold_recovery_rejects_finish_writes_without_a_valid_finalization_marker() -> TestResult {
    let source = nested_source("collect", "choose")?;
    let prepared = prepare(
        &source,
        &[SlotValue::I64(3), SlotValue::I64(5)],
        &[Taint::Secret, Taint::DerivedFromSecret],
    )?;
    let directory = tempfile::tempdir()?;
    let journal = Arc::new(FjallJournal::open(directory.path(), None)?);
    journal.commit_run_submission(&prepared.submission, RuntimePolicy::Strict)?;
    let initial_len = journal.events_for_run_full(RUN)?.len();
    let cut_events = {
        let mut runtime = runtime(journal.clone())?;
        runtime.activate_owned_submission(RUN, prepared.source_digest)?;
        let mut cut = None;
        for _ in 0..512 {
            runtime.tick_all()?;
            if runtime.counters_snapshot().runs_failed != 0 {
                return Err("valid Collect trace failed before finish cut".into());
            }
            let events = journal.events_for_run_full(RUN)?;
            if has_finish_marker(&events) {
                cut = Some(events);
                break;
            }
        }
        cut.ok_or("CollectFinish marker write was not reached")?
    };
    drop(journal);
    let suffix = cut_events
        .get(initial_len..)
        .ok_or("submission prefix longer than cut")?;

    for corruption in [
        FinishCorruption::WrongCollector,
        FinishCorruption::PaginationBytes,
        FinishCorruption::TrailingBytes,
        FinishCorruption::StrippedMarker,
        FinishCorruption::NoExtra,
    ] {
        let dir = tempfile::tempdir()?;
        let corrupt = Arc::new(FjallJournal::open(dir.path(), None)?);
        corrupt.commit_run_submission(&prepared.submission, RuntimePolicy::Strict)?;
        let mut mutated = suffix.to_vec();
        if !mutate_finish_marker(&mut mutated, corruption)? {
            return Err(format!("{corruption:?}: no finish marker to mutate").into());
        }
        corrupt.append_strict_batch(&mutated)?;
        let before = corrupt.events_for_run_full(RUN)?;
        drop(corrupt);
        let reopened = Arc::new(FjallJournal::open(dir.path(), None)?);
        let runtime = runtime(reopened.clone())?;
        match runtime.recover_product(RUN) {
            Err(RuntimeError::Recovery { error })
                if error.ends_with(corruption.expected_error()) => {}
            other => return Err(format!("{corruption:?}: unexpected recovery {other:?}").into()),
        }
        if !matches!(
            runtime.inspect_run_state(RUN),
            Err(RuntimeError::RunNotFound)
        ) {
            return Err(format!("{corruption:?}: rejected recovery exposed run state").into());
        }
        if reopened.events_for_run_full(RUN)? != before {
            return Err(format!("{corruption:?}: rejected recovery mutated journal").into());
        }
    }
    Ok(())
}
