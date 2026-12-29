use super::decision::{RowsVerdict, judge};
use super::*;
use crate::constants::{
    JOURNAL_KEY_BYTES, MAGIC_INDEX_RECORD, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    MAX_RUN_HEADER_BYTES, RUN_ONLY_KEY_BYTES,
};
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

fn visit(journal: &FjallJournal, rows: usize, bytes: usize) -> TestResult<Vec<StartupRun>> {
    let mut seen = Vec::new();
    journal.try_for_each_startup_run_bounded(nonzero(rows)?, nonzero(bytes)?, |found| {
        seen.push(found);
        Ok::<(), JournalError>(())
    })?;
    Ok(seen)
}

fn collect(journal: &FjallJournal, rows: usize, bytes: usize) -> TestResult<Vec<u64>> {
    Ok(visit(journal, rows, bytes)?
        .iter()
        .map(|found| found.run.get())
        .collect())
}

fn states(journal: &FjallJournal, rows: usize, bytes: usize) -> TestResult<Vec<(u64, String)>> {
    Ok(visit(journal, rows, bytes)?
        .iter()
        .map(|found| (found.run.get(), format!("{:?}", found.state)))
        .collect())
}

fn all(ids: std::ops::RangeInclusive<u64>, state: &str) -> Vec<(u64, String)> {
    ids.map(|id| (id, state.to_owned())).collect()
}

#[test]
fn startup_union_includes_header_only_event_only_and_overlap_once_in_order() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    journal.put_run_header(&header(3))?;
    journal.put_run_header(&header(1))?;
    journal.append_strict(&accepted(2))?;
    journal.append_strict(&accepted(3))?;
    journal.append_strict(&JournalEvent::StepStarted {
        run: RunId::new(2),
        seq: EventSeq::new(1),
        step: StepIdx::ZERO,
        attempt: 1,
    })?;
    check_assert_eq!(collect(&journal, 5, 4096)?, [1, 2, 3]);
    Ok(())
}

#[test]
fn row_and_byte_limits_count_the_rows_of_one_run_in_both_keyspaces() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    journal.put_run_header(&header(1))?;
    append_admitted(&journal, 1)?;
    let total = total_encoded_bytes(&journal)?;
    let below = total.checked_sub(1).ok_or("fixture bytes")?;
    let large = format!("TooLarge {{ rows: 3, encoded_bytes: {total} }}");
    check_assert_eq!(states(&journal, 3, total)?, all(1..=1, "Live"));
    check_assert_eq!(states(&journal, 2, total)?, all(1..=1, &large));
    check_assert_eq!(states(&journal, 3, below)?, all(1..=1, &large));
    Ok(())
}

#[test]
fn a_damaged_row_damages_its_own_run_and_only_a_key_without_a_run_ends_the_scan() -> TestResult {
    for case in 0u8..=10 {
        let dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(dir.path(), None)?;
        journal.put_run_header(&header(1))?;
        journal.append_strict(&accepted(1))?;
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
        let mut seen = Vec::new();
        let result =
            journal.try_for_each_startup_run_bounded(nonzero(3)?, nonzero(4096)?, |found| {
                seen.push(found);
                Ok::<(), JournalError>(())
            });
        if !matches!(case, 0 | 1 | 5 | 6) {
            result?;
            let [first, second] = <[StartupRun; 2]>::try_from(seen).map_err(|_| "two runs")?;
            check_assert_eq!((first.run.get(), second.run.get()), (1, 2));
            check_condition!(matches!(first.state, StartupRunState::NeverAdmitted));
            check_damage(case, second.state)?;
            continue;
        }
        check_condition!(matches!(
            result,
            Err(StartupDiscoveryError::Storage(
                JournalError::MalformedKeyspaceRow { .. }
            ))
        ));
        check_assert_eq!(seen.len(), 0);
    }
    Ok(())
}

fn check_damage(case: u8, state: StartupRunState) -> TestResult {
    let StartupRunState::Damaged(error) = state else {
        return Err(format!("case {case}: {state:?}").into());
    };
    match case {
        2 | 7 => check_condition!(
            matches!(error, JournalError::WrongRun { expected, actual } if expected == RunId::new(2) && actual == RunId::new(3))
        ),
        3 => check_condition!(
            matches!(error, JournalError::ReplayEnvelopeSequenceMismatch { run, envelope_seq: 9, payload_seq: 2 } if run == RunId::new(2))
        ),
        4 => check_condition!(
            matches!(error, JournalError::RecordKindPayloadMismatch { envelope_kind, payload_kind } if envelope_kind == RecordKind::RunInputs.id() && payload_kind == RecordKind::RunHeader.id())
        ),
        8 => check_condition!(
            matches!(error, JournalError::ReplayKeyMismatch { run, .. } if run == RunId::new(2))
        ),
        9 => check_condition!(
            matches!(error, JournalError::ReplayEnvelopeSequenceMismatch { run, envelope_seq: 9, payload_seq: 0 } if run == RunId::new(2))
        ),
        10 => check_condition!(
            matches!(error, JournalError::RecordKindPayloadMismatch { envelope_kind, payload_kind } if envelope_kind == RecordKind::RunFinished.id() && payload_kind == RecordKind::RunAccepted.id())
        ),
        _ => return Err("unexpected corruption case".into()),
    }
    Ok(())
}

#[test]
fn visitors_observe_complete_pinned_union_despite_callback_writes() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    journal.put_run_header(&header(1))?;
    journal.append_strict(&accepted(2))?;
    let mut seen = Vec::new();
    journal.try_for_each_startup_run_bounded(nonzero(2)?, nonzero(4096)?, |found| {
        if found.run == RunId::new(1) {
            journal.put_run_header(&header(3))?;
            journal.append_strict(&accepted(4))?;
        }
        seen.push(found.run.get());
        Ok::<(), JournalError>(())
    })?;
    check_assert_eq!(seen, [1, 2]);
    check_assert_eq!(collect(&journal, 4, 4096)?, [1, 2, 3, 4]);
    Ok(())
}

#[test]
fn header_and_event_scans_share_one_snapshot_acquisition() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    journal.put_run_header(&header(1))?;
    journal.append_strict(&accepted(2))?;
    let mut scan = RunScan::new(&journal)?;
    let mut batch = journal.batch();
    batch.put_run_header(&header(3))?;
    batch.append_event(&accepted(4))?;
    batch.strict().commit()?;
    let mut seen = Vec::new();
    while let Some(rows) = scan.next_run(RunLimit {
        rows: 4,
        encoded_bytes: 4096,
    })? {
        seen.push(rows.run.get());
    }
    check_assert_eq!(seen, [1, 2]);
    check_assert_eq!(collect(&journal, 4, 4096)?, [1, 2, 3, 4]);
    Ok(())
}

#[test]
fn visitor_refusal_is_returned_without_visiting_later_runs() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    journal.put_run_header(&header(1))?;
    journal.append_strict(&accepted(2))?;
    let mut seen = Vec::new();
    let result = journal.try_for_each_startup_run_bounded(nonzero(2)?, nonzero(4096)?, |found| {
        seen.push(found.run.get());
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

/// Appends accept + admission: an admitted, unfinished run with two event rows.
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
fn never_admitted_runs_are_reported_as_such() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    for id in 1..=5 {
        journal.put_run_header(&header(id))?;
    }
    for id in 6..=8 {
        journal.append_strict(&accepted(id))?;
    }
    check_assert_eq!(states(&journal, 1, 4096)?, all(1..=8, "NeverAdmitted"));
    Ok(())
}

#[test]
fn a_finished_run_is_over_however_large_it_is() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    for id in 1..=5 {
        journal.put_run_header(&header(id))?;
        append_finished(&journal, id)?;
    }
    journal.put_run_header(&header(6))?;
    append_admitted(&journal, 6)?;
    let mut expected = all(1..=5, "Over");
    expected.extend(all(6..=6, "Live"));
    check_assert_eq!(states(&journal, 3, 1 << 20)?, expected);
    Ok(())
}

#[test]
fn healthy_runs_never_share_a_limit() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    for id in 1..=1_024 {
        journal.put_run_header(&header(id))?;
        append_admitted(&journal, id)?;
    }
    check_assert_eq!(states(&journal, 3, 1024)?, all(1..=1_024, "Live"));
    Ok(())
}

#[test]
fn a_run_is_judged_by_its_own_rows_alone() {
    let all = [false, true];
    for (damaged, over, fits, admitted) in all.into_iter().flat_map(|damaged| {
        all.into_iter().flat_map(move |over| {
            all.into_iter()
                .flat_map(move |fits| all.map(|admitted| (damaged, over, fits, admitted)))
        })
    }) {
        let expected = match (damaged, over, fits, admitted) {
            (true, _, _, _) => RowsVerdict::Damaged,
            (false, true, _, _) => RowsVerdict::Over,
            (false, false, false, _) => RowsVerdict::TooLarge,
            (false, false, true, false) => RowsVerdict::NeverAdmitted,
            (false, false, true, true) => RowsVerdict::Live,
        };
        assert_eq!(judge(damaged, over, fits, admitted), expected);
    }
}

/// Regression: every start read and decoded every row of every run that ever ended. What
/// lies between the ends of such a history is not read, so damage there is not found.
#[test]
fn the_middle_of_a_run_that_is_over_is_not_read() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    append_admitted(&journal, 1)?;
    for seq in 2..40 {
        journal.append_strict(&step(1, seq))?;
    }
    let broken = run_event_key(RunId::new(1), EventSeq::new(20))?;
    journal.events.insert(broken, [0u8; 4])?;
    let live = visit(&journal, 100, 1 << 20)?;
    check_condition!(matches!(
        live.as_slice(),
        [StartupRun {
            state: StartupRunState::Damaged(_),
            ..
        }]
    ));
    journal.append_strict(&JournalEvent::RunFinished {
        run: RunId::new(1),
        seq: EventSeq::new(40),
        result: SlotIdx::new(0),
        attempt: 1,
    })?;
    let over = visit(&journal, 100, 1 << 20)?;
    check_condition!(matches!(
        over.as_slice(),
        [StartupRun { state: StartupRunState::Over, admission: Some(admission), .. }]
            if admission.policy == RuntimePolicy::Strict
    ));
    Ok(())
}

fn step(id: u64, seq: u64) -> JournalEvent {
    JournalEvent::StepStarted {
        run: RunId::new(id),
        seq: EventSeq::new(seq),
        step: StepIdx::ZERO,
        attempt: 1,
    }
}

#[path = "startup_ticket_tests.rs"]
mod startup_ticket;
