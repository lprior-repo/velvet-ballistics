use super::*;
use crate::test_checks::require;
use crate::types::{JournalWriterFlushReport, JournalWriterQueueProfileCounts};

use crate::{EventSeq, JournalEvent, JournalWriterQueue, StorageLimits};
use vb_core::{AggregateResourceBudget, CapabilitySet, RuntimePolicy};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn record(
    run: u64,
    inputs: Box<[(SlotIdx, SlotValue)]>,
) -> Result<RunInputsRecord, Box<dyn std::error::Error>> {
    let workflow = super::tests::workflow()?;
    let artifact =
        crate::admission::prepare_compiled_artifact(&workflow, RuntimePolicy::Strict, &[])?;
    Ok(RunInputsRecord::new(
        RunId::new(run),
        artifact.digest,
        WorkflowDigest::from_bytes([2; 32]),
        &workflow,
        inputs,
    )?)
}

pub(super) fn scalar_record(
    run: u64,
    value: i64,
) -> Result<RunInputsRecord, Box<dyn std::error::Error>> {
    record(run, Box::from([(SlotIdx::new(0), SlotValue::I64(value))]))
}

pub(super) fn receipt(
    record: &RunInputsRecord,
    seq: u64,
) -> Result<JournalEvent, Box<dyn std::error::Error>> {
    let workflow = super::tests::workflow()?;
    let artifact =
        crate::admission::prepare_compiled_artifact(&workflow, RuntimePolicy::Strict, &[])?;
    let budget = AggregateResourceBudget::from_workflow(&workflow)?;
    Ok(JournalEvent::RunAdmissionBudget {
        run: record.run(),
        seq: EventSeq::new(seq),
        artifact_digest: record.artifact_digest(),
        input_digest: RunInputBinding::Digest(record.input_digest()),
        policy_pin: RunPolicyPin::Pinned(artifact.policy_digest),
        granted_capabilities: CapabilitySet::empty(),
        policy: RuntimePolicy::Strict,
        budget,
    })
}

pub(super) fn accepted(
    record: &RunInputsRecord,
    seq: u64,
    workflow: WorkflowDigest,
) -> JournalEvent {
    JournalEvent::RunAccepted {
        run: record.run(),
        seq: EventSeq::new(seq),
        workflow,
    }
}

#[track_caller]
fn assert_no_rows(run: RunId, events: &[JournalEvent], inputs: Option<&RunInputsRecord>) {
    assert_eq!(events, &[], "unexpected events for {run:?}");
    assert_eq!(inputs, None, "unexpected inputs for {run:?}");
}

fn assert_direct_commit(
    events: &[JournalEvent],
    expected: &[JournalEvent],
    retained: &RunInputsRecord,
    record: &RunInputsRecord,
    digest: WorkflowDigest,
) {
    assert_eq!(events, expected);
    assert_eq!(retained, record);
    assert_eq!(retained.input_digest(), digest);
}

#[track_caller]
fn assert_conflict_preserved(
    events: &[JournalEvent],
    expected: &[JournalEvent],
    retained: Option<&RunInputsRecord>,
    first: &RunInputsRecord,
    conflict: &RunInputsRecord,
) {
    assert_eq!(events, expected);
    assert_eq!(retained, Some(first));
    assert_eq!(conflict.run(), first.run());
    assert_ne!(conflict.input_digest(), first.input_digest());
}

fn assert_pending_conflict(counts: JournalWriterQueueProfileCounts) {
    assert_eq!(
        counts.journaled, 2,
        "both conflicting entries must remain queued"
    );
    assert_eq!(counts.strict, 0);
}

fn assert_duplicate_flush(
    report: JournalWriterFlushReport,
    remaining: JournalWriterQueueProfileCounts,
) {
    assert_eq!(report.drained, 3);
    assert_eq!(report.written, 3);
    assert_eq!(remaining.journaled, 0);
    assert_eq!(remaining.strict, 0);
}

fn assert_distinct_history(events: &[JournalEvent], expected: &JournalEvent) {
    assert_eq!(events, std::slice::from_ref(expected));
}

fn assert_distinct_commits(
    first: &RunInputsRecord,
    distinct: &RunInputsRecord,
    first_row: Option<&RunInputsRecord>,
    distinct_row: Option<&RunInputsRecord>,
    committed: &[JournalEvent],
    expected: &[JournalEvent],
) {
    assert_ne!(first.run(), distinct.run());
    assert_eq!(first_row, Some(first));
    assert_eq!(distinct_row, Some(distinct));
    assert_eq!(committed, expected);
}

#[track_caller]
fn assert_reserved(counts: JournalWriterQueueProfileCounts) {
    assert_eq!(
        counts.journaled, 1,
        "failed operation lost the original reservation"
    );
    assert_eq!(counts.strict, 0);
}

fn assert_retry_commit(
    retry: JournalWriterFlushReport,
    remaining: JournalWriterQueueProfileCounts,
    events: &[JournalEvent],
    expected: &JournalEvent,
    row: Option<&RunInputsRecord>,
    record: &RunInputsRecord,
) {
    assert_eq!(retry.drained, 1);
    assert_eq!(retry.written, 1);
    assert_eq!(remaining.journaled, 0);
    assert_eq!(remaining.strict, 0);
    assert_eq!(events, std::slice::from_ref(expected));
    assert_eq!(row, Some(record));
}

#[test]
fn direct_admission_rejects_mismatched_and_ambiguous_authority_before_writes() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let expected = scalar_record(701, 11)?;
    let mismatched = scalar_record(701, 22)?;
    let result = journal.append_runtime_admission_batch(
        &[receipt(&expected, 0)?],
        &mismatched,
        crate::types::DurabilityProfile::Strict,
    );
    require(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        format_args!("{result:?}"),
    )?;
    assert_no_rows(
        expected.run(),
        &journal.events_for_run(expected.run())?,
        journal.run_inputs(expected.run())?.as_ref(),
    );

    let duplicate_receipts = [receipt(&expected, 0)?, receipt(&expected, 1)?];
    let result = journal.append_runtime_admission_batch(
        &duplicate_receipts,
        &expected,
        crate::types::DurabilityProfile::Strict,
    );
    require(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        format_args!("{result:?}"),
    )?;
    assert_no_rows(
        expected.run(),
        &journal.events_for_run(expected.run())?,
        journal.run_inputs(expected.run())?.as_ref(),
    );

    let wrong_workflow = [
        accepted(&expected, 0, WorkflowDigest::from_bytes([9; 32])),
        receipt(&expected, 1)?,
    ];
    let result = journal.append_runtime_admission_batch(
        &wrong_workflow,
        &expected,
        crate::types::DurabilityProfile::Strict,
    );
    require(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        format_args!("{result:?}"),
    )?;
    assert_no_rows(
        expected.run(),
        &journal.events_for_run(expected.run())?,
        journal.run_inputs(expected.run())?.as_ref(),
    );
    Ok(())
}

#[test]
fn direct_admission_persists_empty_and_nonempty_inputs_with_matching_workflow() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let empty = Vec::<(SlotIdx, SlotValue)>::new().into_boxed_slice();
    let nonempty = vec![(SlotIdx::new(0), SlotValue::I64(17))].into_boxed_slice();
    for (run, values) in [(702, empty), (703, nonempty)] {
        let record = record(run, values)?;
        let workflow = record.workflow_digest();
        let events = [accepted(&record, 0, workflow), receipt(&record, 1)?];
        journal.append_runtime_admission_batch(
            &events,
            &record,
            crate::types::DurabilityProfile::Strict,
        )?;
        let retained = journal
            .run_inputs(record.run())?
            .ok_or("missing committed inputs")?;
        assert_direct_commit(
            &journal.events_for_run(record.run())?,
            &events,
            &retained,
            &record,
            compute_input_digest(retained.inputs())?,
        );
    }
    Ok(())
}

#[test]
fn direct_admission_does_not_replace_an_existing_run_input_row() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let first = scalar_record(706, 17)?;
    let conflict = scalar_record(706, 18)?;
    journal.append_runtime_admission_batch(
        &[receipt(&first, 0)?],
        &first,
        crate::types::DurabilityProfile::Strict,
    )?;
    let result = journal.append_runtime_admission_batch(
        &[receipt(&conflict, 1)?],
        &conflict,
        crate::types::DurabilityProfile::Strict,
    );
    require(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        format_args!("{result:?}"),
    )?;
    assert_conflict_preserved(
        &journal.events_for_run(first.run())?,
        &[receipt(&first, 0)?],
        journal.run_inputs(first.run())?.as_ref(),
        &first,
        &conflict,
    );
    Ok(())
}

#[test]
fn queued_inputs_reject_conflicts_atomically_and_allow_only_matching_duplicates() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(8, 8, StorageLimits::DEFAULT)?;
    let first = scalar_record(704, 11)?;
    let conflict = scalar_record(704, 22)?;
    queue.enqueue_journaled_admission_batch(vec![receipt(&first, 0)?], first.clone())?;
    queue.enqueue_journaled_admission_batch(vec![receipt(&conflict, 1)?], conflict.clone())?;
    let result = queue.flush_batch_durable(&journal);
    require(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        format_args!("{result:?}"),
    )?;
    assert_pending_conflict(queue.pending_profile_counts()?);
    assert_no_rows(
        first.run(),
        &journal.events_for_run(first.run())?,
        journal.run_inputs(first.run())?.as_ref(),
    );

    let distinct = scalar_record(705, 33)?;
    let valid_queue = JournalWriterQueue::new(8, 8, StorageLimits::DEFAULT)?;
    valid_queue.enqueue_journaled_admission_batch(vec![receipt(&first, 0)?], first.clone())?;
    valid_queue.enqueue_journaled_admission_batch(vec![receipt(&first, 1)?], first.clone())?;
    valid_queue
        .enqueue_journaled_admission_batch(vec![receipt(&distinct, 0)?], distinct.clone())?;
    let report = valid_queue.flush_batch_durable(&journal)?;
    assert_duplicate_flush(report, valid_queue.pending_profile_counts()?);
    let committed = journal.events_for_run(first.run())?;
    assert_distinct_commits(
        &first,
        &distinct,
        journal.run_inputs(first.run())?.as_ref(),
        journal.run_inputs(distinct.run())?.as_ref(),
        &committed,
        &[receipt(&first, 0)?, receipt(&first, 1)?],
    );
    assert_distinct_history(
        &journal.events_for_run(distinct.run())?,
        &receipt(&distinct, 0)?,
    );

    valid_queue
        .enqueue_journaled_admission_batch(vec![receipt(&conflict, 2)?], conflict.clone())?;
    let result = valid_queue.flush_batch_durable(&journal);
    require(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        format_args!("{result:?}"),
    )?;
    assert_reserved(valid_queue.pending_profile_counts()?);
    assert_conflict_preserved(
        &journal.events_for_run(first.run())?,
        &committed,
        journal.run_inputs(first.run())?.as_ref(),
        &first,
        &conflict,
    );
    Ok(())
}

#[test]
fn queued_admission_bounds_and_staging_failures_preserve_rows_and_reservations() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let first = scalar_record(707, 11)?;
    let overflow = scalar_record(708, 22)?;
    let full = JournalWriterQueue::new(1, 1, StorageLimits::DEFAULT)?;
    full.enqueue_journaled_admission_batch(vec![receipt(&first, 0)?], first.clone())?;
    let result =
        full.enqueue_journaled_admission_batch(vec![receipt(&overflow, 0)?], overflow.clone());
    require(
        matches!(result, Err(JournalError::QueueFull)),
        format_args!("{result:?}"),
    )?;
    assert_reserved(full.pending_profile_counts()?);
    assert_no_rows(
        first.run(),
        &journal.events_for_run(first.run())?,
        journal.run_inputs(first.run())?.as_ref(),
    );
    assert_no_rows(
        overflow.run(),
        &journal.events_for_run(overflow.run())?,
        journal.run_inputs(overflow.run())?.as_ref(),
    );

    let invalid_seq = scalar_record(709, 33)?;
    let staging = JournalWriterQueue::new(2, 2, StorageLimits::DEFAULT)?;
    let rejected = staging.enqueue_journaled_admission_batch(
        vec![receipt(&invalid_seq, u64::MAX)?],
        invalid_seq.clone(),
    );
    require(
        matches!(rejected, Err(JournalError::SequenceOverflow)),
        format_args!("{rejected:?}"),
    )?;
    require(
        staging.pending_events()?.is_empty(),
        "rejected event was queued",
    )?;
    staging.enqueue_journaled_admission_batch(
        vec![receipt(&invalid_seq, u64::MAX - 1)?],
        invalid_seq.clone(),
    )?;
    // The independent staging guard must still reject corruption after enqueue.
    staging.corrupt_pending_admission_seq()?;
    let result = staging.flush_batch_durable(&journal);
    require(
        matches!(result, Err(JournalError::SequenceOverflow)),
        format_args!("{result:?}"),
    )?;
    assert_reserved(staging.pending_profile_counts()?);
    assert_no_rows(
        invalid_seq.run(),
        &journal.events_for_run(invalid_seq.run())?,
        journal.run_inputs(invalid_seq.run())?.as_ref(),
    );

    let commit_failure = scalar_record(710, 44)?;
    let committed = JournalWriterQueue::new(2, 2, StorageLimits::DEFAULT)?;
    committed.enqueue_journaled_admission_batch(
        vec![receipt(&commit_failure, 0)?],
        commit_failure.clone(),
    )?;
    journal.fail_next_batch_commit_for_test();
    let result = committed.flush_batch_durable(&journal);
    require(
        matches!(result, Err(JournalError::Fjall(fjall::Error::Io(_)))),
        format_args!("{result:?}"),
    )?;
    assert_reserved(committed.pending_profile_counts()?);
    assert_no_rows(
        commit_failure.run(),
        &journal.events_for_run(commit_failure.run())?,
        journal.run_inputs(commit_failure.run())?.as_ref(),
    );
    let retry = committed.flush_batch_durable(&journal)?;
    assert_retry_commit(
        retry,
        committed.pending_profile_counts()?,
        &journal.events_for_run(commit_failure.run())?,
        &receipt(&commit_failure, 0)?,
        journal.run_inputs(commit_failure.run())?.as_ref(),
        &commit_failure,
    );
    Ok(())
}
