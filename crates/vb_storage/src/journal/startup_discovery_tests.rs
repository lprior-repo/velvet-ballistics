use super::decision::classify_startup_run;
use super::*;
use crate::constants::{MAGIC_INDEX_RECORD, MAX_RUN_HEADER_BYTES, RUN_ONLY_KEY_BYTES};
use crate::keys::{run_event_key, run_header_key};
use crate::{EventSeq, JournalEvent, RecordKind, RunHeaderRecord, encode_record};
use vb_core::{CapabilitySet, RuntimePolicy, SlotIdx, StepIdx, WorkflowDigest, WorkflowId};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn header(id: u64) -> RunHeaderRecord {
    RunHeaderRecord {
        run: RunId::new(id),
        workflow_id: WorkflowId::new(1),
        compiled_digest: WorkflowDigest::from_bytes([7; 32]),
        status: 0,
        accepted_at_ms: 0,
    }
}

fn accepted(id: u64) -> JournalEvent {
    JournalEvent::RunAccepted {
        run: RunId::new(id),
        seq: EventSeq::ZERO,
        workflow: WorkflowDigest::from_bytes([7; 32]),
    }
}

fn admission(id: u64) -> JournalEvent {
    JournalEvent::RunAdmission {
        run: RunId::new(id),
        seq: EventSeq::new(1),
        artifact_digest: WorkflowDigest::from_bytes([9; 32]),
        input_digest: crate::RunInputBinding::Digest(WorkflowDigest::from_bytes([10; 32])),
        policy_pin: crate::RunPolicyPin::Pinned(WorkflowDigest::from_bytes([9; 32])),
        granted_capabilities: CapabilitySet::empty(),
        policy: RuntimePolicy::Strict,
    }
}

fn finished(id: u64) -> JournalEvent {
    JournalEvent::RunFinished {
        run: RunId::new(id),
        seq: EventSeq::new(2),
        result: SlotIdx::new(0),
        attempt: 1,
    }
}

/// Appends accept + admission: a live, admitted run with two event rows.
fn append_admitted(journal: &FjallJournal, id: u64) -> TestResult {
    journal.append_strict(&accepted(id))?;
    journal.append_strict(&admission(id))?;
    Ok(())
}

/// Appends accept + admission + finished: an admitted run whose newest event is terminal.
fn append_finished(journal: &FjallJournal, id: u64) -> TestResult {
    append_admitted(journal, id)?;
    journal.append_strict(&finished(id))?;
    Ok(())
}

fn nonzero(value: usize) -> TestResult<NonZeroUsize> {
    NonZeroUsize::new(value).ok_or_else(|| "nonzero fixture limit required".into())
}

fn header_bytes(item: &RunHeaderRecord, kind: RecordKind, sequence: u64) -> TestResult<Vec<u8>> {
    Ok(encode_record(
        MAGIC_INDEX_RECORD,
        kind,
        sequence,
        item,
        MAX_RUN_HEADER_BYTES,
    )?)
}

fn event_bytes(item: &JournalEvent, kind: RecordKind, sequence: u64) -> TestResult<Vec<u8>> {
    Ok(encode_record(
        MAGIC_JOURNAL_EVENT,
        kind,
        sequence,
        item,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?)
}

fn collect(journal: &FjallJournal, rows: usize, bytes: usize) -> TestResult<Vec<u64>> {
    let mut seen = Vec::new();
    journal.try_for_each_startup_run_bounded(nonzero(rows)?, nonzero(bytes)?, |run| {
        seen.push(run.get());
        Ok::<(), JournalError>(())
    })?;
    Ok(seen)
}

fn total_encoded_bytes(journal: &FjallJournal) -> TestResult<usize> {
    let snapshot = journal.database.snapshot();
    let mut total = 0usize;
    for keyspace in [&journal.run_header, &journal.events] {
        for item in snapshot.iter(keyspace) {
            let (_key, value) = item.into_inner()?;
            total = total
                .checked_add(value.len())
                .ok_or("fixture byte total overflow")?;
        }
    }
    Ok(total)
}

#[test]
fn startup_union_visits_only_admitted_runs_in_order() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    journal.put_run_header(&header(1))?;
    journal.put_run_header(&header(3))?;
    append_admitted(&journal, 2)?;
    journal.append_strict(&JournalEvent::StepStarted {
        run: RunId::new(2),
        seq: EventSeq::new(2),
        step: StepIdx::ZERO,
        attempt: 1,
    })?;
    append_admitted(&journal, 3)?;
    journal.append_strict(&accepted(4))?;
    check_assert_eq!(collect(&journal, 16, 4096)?, [2, 3]);
    Ok(())
}

#[test]
fn never_admitted_runs_are_skipped_and_never_charged() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    for id in 1..=5 {
        journal.put_run_header(&header(id))?;
    }
    for id in 6..=8 {
        journal.append_strict(&accepted(id))?;
    }
    check_assert_eq!(collect(&journal, 1, 1)?, Vec::<u64>::new());
    Ok(())
}

#[test]
fn finished_history_is_visited_but_does_not_consume_the_live_budget() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    for id in 1..=5 {
        journal.put_run_header(&header(id))?;
        append_finished(&journal, id)?;
    }
    journal.put_run_header(&header(6))?;
    append_admitted(&journal, 6)?;
    check_assert_eq!(collect(&journal, 3, 1 << 20)?, [1, 2, 3, 4, 5, 6]);
    Ok(())
}

#[test]
fn live_rows_above_the_row_bound_are_refused_before_any_visit() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    for id in 1..=2 {
        journal.put_run_header(&header(id))?;
        append_admitted(&journal, id)?;
    }
    let mut called = 0usize;
    let result = journal.try_for_each_startup_run_bounded(nonzero(5)?, nonzero(4096)?, |_run| {
        called = called
            .checked_add(1)
            .ok_or(JournalError::SequenceOverflow)?;
        Ok::<(), JournalError>(())
    });
    check_condition!(matches!(
        result,
        Err(StartupDiscoveryError::RowLimitExceeded { limit: 5 })
    ));
    check_assert_eq!(called, 0);
    Ok(())
}

#[test]
fn live_row_and_byte_limits_count_header_and_event_rows_of_admitted_runs() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    journal.put_run_header(&header(1))?;
    append_admitted(&journal, 1)?;
    let total = total_encoded_bytes(&journal)?;
    let mut called = 0usize;
    let rows_refused =
        journal.try_for_each_startup_run_bounded(nonzero(2)?, nonzero(total)?, |_run| {
            called = called
                .checked_add(1)
                .ok_or(JournalError::SequenceOverflow)?;
            Ok::<(), JournalError>(())
        });
    check_condition!(matches!(
        rows_refused,
        Err(StartupDiscoveryError::RowLimitExceeded { limit: 2 })
    ));
    let bytes_refused = journal.try_for_each_startup_run_bounded(
        nonzero(3)?,
        nonzero(
            total
                .checked_sub(1)
                .ok_or("fixture byte total must be positive")?,
        )?,
        |_run| {
            called = called
                .checked_add(1)
                .ok_or(JournalError::SequenceOverflow)?;
            Ok::<(), JournalError>(())
        },
    );
    check_condition!(matches!(
        bytes_refused,
        Err(StartupDiscoveryError::ByteLimitExceeded { .. })
    ));
    check_assert_eq!(called, 0);
    check_assert_eq!(collect(&journal, 3, total)?, [1]);
    Ok(())
}

#[test]
fn admission_decision_table_matches_the_documented_bound() -> TestResult {
    for has_events in [false, true] {
        for has_admission in [false, true] {
            for is_terminal in [false, true] {
                let decision = classify_startup_run(has_events, has_admission, is_terminal);
                let expected = match (has_admission, has_events) {
                    (false, _) => Ok(None),
                    (true, false) => Err(()),
                    (true, true) => Ok(Some(!is_terminal)),
                };
                check_assert_eq!(decision, expected);
            }
        }
    }
    Ok(())
}

#[test]
fn corrupt_header_or_event_prevents_all_callbacks_after_valid_candidates() -> TestResult {
    for case in 0u8..=10 {
        let dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(dir.path(), None)?;
        journal.put_run_header(&header(1))?;
        append_admitted(&journal, 1)?;
        if case <= 4 {
            let key = match case {
                0 => vec![0x7f],
                1 => vec![0xff; RUN_ONLY_KEY_BYTES],
                _ => run_header_key(RunId::new(2))?.to_vec(),
            };
            let item = header(if case == 2 { 3 } else { 2 });
            let kind = if case == 4 {
                RecordKind::RunInputs
            } else {
                RecordKind::RunHeader
            };
            let sequence = if case == 3 { 9 } else { item.run.get() };
            journal
                .run_header
                .insert(key, header_bytes(&item, kind, sequence)?)?;
        } else {
            let key = match case {
                5 => vec![0x7f],
                6 => vec![0xff; JOURNAL_KEY_BYTES],
                8 => run_event_key(RunId::new(2), EventSeq::new(1))?.to_vec(),
                _ => run_event_key(RunId::new(2), EventSeq::ZERO)?.to_vec(),
            };
            let item = accepted(if case == 7 { 3 } else { 2 });
            let kind = if case == 10 {
                RecordKind::RunFinished
            } else {
                RecordKind::RunAccepted
            };
            let sequence = if case == 9 { 9 } else { 0 };
            journal
                .events
                .insert(key, event_bytes(&item, kind, sequence)?)?;
        }
        let mut called = 0usize;
        let result =
            journal.try_for_each_startup_run_bounded(nonzero(3)?, nonzero(4096)?, |_run| {
                called = called
                    .checked_add(1)
                    .ok_or(JournalError::SequenceOverflow)?;
                Ok::<(), JournalError>(())
            });
        match case {
            0 | 1 | 5 | 6 => check_condition!(matches!(
                result,
                Err(StartupDiscoveryError::Storage(
                    JournalError::MalformedKeyspaceRow { .. }
                ))
            )),
            2 | 7 => check_condition!(
                matches!(result, Err(StartupDiscoveryError::Storage(JournalError::WrongRun { expected, actual })) if expected == RunId::new(2) && actual == RunId::new(3))
            ),
            3 => check_condition!(
                matches!(result, Err(StartupDiscoveryError::Storage(JournalError::ReplayEnvelopeSequenceMismatch { run, envelope_seq: 9, payload_seq: 2 })) if run == RunId::new(2))
            ),
            4 => check_condition!(
                matches!(result, Err(StartupDiscoveryError::Storage(JournalError::RecordKindPayloadMismatch { envelope_kind, payload_kind })) if envelope_kind == RecordKind::RunInputs.id() && payload_kind == RecordKind::RunHeader.id())
            ),
            8 => check_condition!(
                matches!(result, Err(StartupDiscoveryError::Storage(JournalError::ReplayKeyMismatch { run, .. })) if run == RunId::new(2))
            ),
            9 => check_condition!(
                matches!(result, Err(StartupDiscoveryError::Storage(JournalError::ReplayEnvelopeSequenceMismatch { run, envelope_seq: 9, payload_seq: 0 })) if run == RunId::new(2))
            ),
            10 => check_condition!(
                matches!(result, Err(StartupDiscoveryError::Storage(JournalError::RecordKindPayloadMismatch { envelope_kind, payload_kind })) if envelope_kind == RecordKind::RunFinished.id() && payload_kind == RecordKind::RunAccepted.id())
            ),
            _ => return Err("unexpected corruption case".into()),
        }
        check_assert_eq!(called, 0);
    }
    Ok(())
}

#[test]
fn visitors_observe_complete_pinned_union_despite_callback_writes() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    journal.put_run_header(&header(1))?;
    append_admitted(&journal, 2)?;
    let mut seen = Vec::new();
    journal.try_for_each_startup_run_bounded(nonzero(4)?, nonzero(4096)?, |run| {
        if run == RunId::new(2) {
            journal.put_run_header(&header(3))?;
            journal.append_strict(&accepted(3))?;
            journal.append_strict(&admission(3))?;
            journal.append_strict(&accepted(4))?;
            journal.append_strict(&admission(4))?;
        }
        seen.push(run.get());
        Ok::<(), JournalError>(())
    })?;
    check_assert_eq!(seen, [2]);
    check_assert_eq!(collect(&journal, 8, 1 << 20)?, [2, 3, 4]);
    Ok(())
}

#[test]
fn header_and_event_scans_share_one_snapshot_acquisition() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    journal.put_run_header(&header(1))?;
    append_admitted(&journal, 2)?;
    let snapshot_calls = std::cell::Cell::new(0usize);
    let observer_calls = std::cell::Cell::new(0usize);
    let mut seen = Vec::new();
    journal.try_for_each_startup_run_with_snapshot(
        nonzero(8)?,
        nonzero(4096)?,
        |run| {
            seen.push(run.get());
            Ok::<(), JournalError>(())
        },
        || {
            snapshot_calls.set(snapshot_calls.get().saturating_add(1));
            journal.database.snapshot()
        },
        || {
            observer_calls.set(observer_calls.get().saturating_add(1));
            let mut batch = journal.batch();
            batch.put_run_header(&header(3))?;
            batch.append_event(&accepted(3))?;
            batch.append_event(&admission(3))?;
            batch.strict().commit()
        },
    )?;
    check_assert_eq!(snapshot_calls.get(), 1);
    check_assert_eq!(observer_calls.get(), 1);
    check_assert_eq!(seen, [2]);
    check_assert_eq!(collect(&journal, 8, 1 << 20)?, [2, 3]);
    Ok(())
}

#[test]
fn visitor_refusal_is_returned_without_visiting_later_runs() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    journal.put_run_header(&header(1))?;
    append_admitted(&journal, 1)?;
    journal.put_run_header(&header(2))?;
    append_admitted(&journal, 2)?;
    let mut seen = Vec::new();
    let result = journal.try_for_each_startup_run_bounded(nonzero(8)?, nonzero(4096)?, |run| {
        seen.push(run.get());
        Err::<(), JournalError>(JournalError::SequenceOverflow)
    });
    check_condition!(matches!(
        result,
        Err(StartupDiscoveryError::Visitor(
            JournalError::SequenceOverflow
        ))
    ));
    check_assert_eq!(seen, [1]);
    Ok(())
}
