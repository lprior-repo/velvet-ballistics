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
    let source = b"atomic admission retained source";
    let source_digest = WorkflowDigest::from_bytes(blake3::hash(source).into());
    Ok(RunInputsRecord::new(
        RunId::new(run),
        artifact.digest,
        source_digest,
        &workflow,
        inputs,
    )?)
}

fn receipt(record: &RunInputsRecord, seq: u64) -> Result<JournalEvent, Box<dyn std::error::Error>> {
    let workflow = workflow()?;
    let artifact = artifact()?;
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

fn unbudgeted_receipt(record: &RunInputsRecord, seq: u64) -> JournalEvent {
    JournalEvent::RunAdmission {
        run: record.run(),
        seq: EventSeq::new(seq),
        artifact_digest: record.artifact_digest(),
        input_digest: RunInputBinding::Digest(record.input_digest()),
        policy_pin: RunPolicyPin::Unverified,
        granted_capabilities: CapabilitySet::empty(),
        policy: RuntimePolicy::Strict,
    }
}

fn deficient_budget_receipt(
    record: &RunInputsRecord,
    seq: u64,
    input_digest: RunInputBinding,
    policy_pin: RunPolicyPin,
) -> Result<JournalEvent, Box<dyn std::error::Error>> {
    let workflow = workflow()?;
    let budget = AggregateResourceBudget::from_workflow(&workflow)?;
    Ok(JournalEvent::RunAdmissionBudget {
        run: record.run(),
        seq: EventSeq::new(seq),
        artifact_digest: record.artifact_digest(),
        input_digest,
        policy_pin,
        granted_capabilities: CapabilitySet::empty(),
        policy: RuntimePolicy::Strict,
        budget,
    })
}

fn accepted(record: &RunInputsRecord, seq: u64, workflow: WorkflowDigest) -> JournalEvent {
    JournalEvent::RunAccepted {
        run: record.run(),
        seq: EventSeq::new(seq),
        workflow,
    }
}

fn workflow() -> Result<vb_core::CompiledWorkflow, Box<dyn std::error::Error>> {
    super::tests::workflow()
}

fn artifact() -> Result<crate::AcceptedArtifact, Box<dyn std::error::Error>> {
    let workflow = workflow()?;
    crate::admission::prepare_compiled_artifact(&workflow, RuntimePolicy::Strict, &[])
        .map_err(Into::into)
}

#[derive(serde::Serialize, serde::Deserialize)]
struct InputsCarrier {
    run: u64,
    artifact_digest: [u8; 32],
    workflow_digest: [u8; 32],
    source_digest: [u8; 32],
    input_digest: [u8; 32],
    inputs: Vec<(u32, SlotValue)>,
}

fn assert_carrier_encoding(roundtrip: &[u8], original: &[u8]) {
    assert_eq!(
        roundtrip, original,
        "test carrier changed the input encoding"
    );
}

fn hostile_record(
    valid: &RunInputsRecord,
    mutated_value: SlotValue,
) -> Result<RunInputsRecord, Box<dyn std::error::Error>> {
    let valid_bytes = postcard::to_allocvec(valid)?;
    let mut carrier: InputsCarrier = postcard::from_bytes(&valid_bytes)?;

    let roundtrip_bytes = postcard::to_allocvec(&carrier)?;
    assert_carrier_encoding(&roundtrip_bytes, &valid_bytes);

    carrier.inputs.first_mut().ok_or("missing input slot")?.1 = mutated_value;
    let hostile_bytes = postcard::to_allocvec(&carrier)?;
    let hostile: RunInputsRecord = postcard::from_bytes(&hostile_bytes)?;
    Ok(hostile)
}

fn duplicate_slot_record(
    valid: &RunInputsRecord,
) -> Result<RunInputsRecord, Box<dyn std::error::Error>> {
    let valid_bytes = postcard::to_allocvec(valid)?;
    let mut carrier: InputsCarrier = postcard::from_bytes(&valid_bytes)?;
    let first = *carrier.inputs.first().ok_or("missing input slot")?;
    carrier.inputs.push(first);
    let hostile_bytes = postcard::to_allocvec(&carrier)?;
    let hostile: RunInputsRecord = postcard::from_bytes(&hostile_bytes)?;
    Ok(hostile)
}

#[track_caller]
fn assert_no_rows(run: RunId, events: &[JournalEvent], inputs: Option<&RunInputsRecord>) {
    assert_eq!(events, &[], "unexpected events for {run:?}");
    assert_eq!(inputs, None, "unexpected inputs for {run:?}");
}

fn assert_hostile_digest(
    hostile: &RunInputsRecord,
    valid: &RunInputsRecord,
    recomputed: WorkflowDigest,
) {
    assert_eq!(hostile.run(), valid.run());
    assert_eq!(hostile.artifact_digest(), valid.artifact_digest());
    assert_eq!(hostile.workflow_digest(), valid.workflow_digest());
    assert_eq!(hostile.source_digest(), valid.source_digest());
    assert_eq!(hostile.input_digest(), valid.input_digest());
    assert_eq!(hostile.inputs(), &[(SlotIdx::new(0), SlotValue::I64(22))]);
    assert_ne!(
        recomputed,
        hostile.input_digest(),
        "tampering preserved the stored digest"
    );
    assert_ne!(
        recomputed,
        valid.input_digest(),
        "modified inputs matched the original digest"
    );
}

#[track_caller]
fn assert_rejected_queue(
    before: JournalWriterQueueProfileCounts,
    after: JournalWriterQueueProfileCounts,
    previous: &str,
    current: &str,
    expected: usize,
) {
    assert_eq!(before.journaled, expected);
    assert_eq!(before.strict, 0);
    assert_eq!(after, before);
    assert_eq!(current, previous);
}

fn assert_empty_flush(report: JournalWriterFlushReport) {
    assert_eq!(report.drained, 0);
    assert_eq!(report.written, 0);
}

#[track_caller]
fn assert_valid_flush(
    report: JournalWriterFlushReport,
    remaining: JournalWriterQueueProfileCounts,
) {
    assert_eq!(report.drained, 2);
    assert_eq!(report.written, 2);
    assert_eq!(remaining.journaled, 0);
    assert_eq!(remaining.strict, 0);
}

#[track_caller]
fn assert_valid_rows(
    events: &[JournalEvent],
    expected: &[JournalEvent],
    row: Option<&RunInputsRecord>,
    valid: &RunInputsRecord,
) {
    assert_eq!(events, expected, "event mismatch for {:?}", valid.run());
    assert_eq!(row, Some(valid), "input mismatch for {:?}", valid.run());
}

fn assert_missing_authority_queue(
    counts: JournalWriterQueueProfileCounts,
    current: &str,
    previous: &str,
) {
    assert_eq!(counts.journaled, 0);
    assert_eq!(counts.strict, 0);
    assert_eq!(current, previous);
}

fn assert_recovered_admission(
    admission: &crate::recovery::RecoveredRunAdmission,
    valid: &RunInputsRecord,
    issued: &crate::AcceptedArtifact,
    budget: &AggregateResourceBudget,
) {
    assert_eq!(
        admission.input_digest,
        RunInputBinding::Digest(valid.input_digest())
    );
    assert_eq!(admission.artifact_digest, valid.artifact_digest());
    assert_eq!(admission.run_id, valid.run());
    assert_eq!(admission.policy, RuntimePolicy::Strict);
    assert_eq!(
        admission.policy_pin,
        RunPolicyPin::Pinned(issued.policy_digest)
    );
    assert_eq!(admission.granted_capabilities, CapabilitySet::empty());
    assert_eq!(admission.budget.as_ref(), Some(budget));
}

#[track_caller]
fn assert_recovered_inputs(
    record: &RunInputsRecord,
    valid: &RunInputsRecord,
    digest: WorkflowDigest,
    workflow: &vb_core::CompiledWorkflow,
) {
    assert_eq!(record.input_digest(), digest);
    assert_eq!(record.workflow_digest(), workflow.digest());
    assert_eq!(record, valid);
}

#[test]
fn a_hostile_decoded_record_carries_mismatched_input_digest() -> TestResult {
    let valid = record(801, Box::from([(SlotIdx::new(0), SlotValue::I64(11))]))?;
    let hostile = hostile_record(&valid, SlotValue::I64(22))?;

    assert_hostile_digest(&hostile, &valid, compute_input_digest(hostile.inputs())?);
    Ok(())
}

#[test]
fn b_direct_fjall_append_rejects_self_inconsistent_digest_with_no_writes() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;

    let valid = record(802, Box::from([(SlotIdx::new(0), SlotValue::I64(11))]))?;
    let hostile = hostile_record(&valid, SlotValue::I64(22))?;

    let events = vec![
        accepted(&hostile, 0, hostile.workflow_digest()),
        receipt(&hostile, 1)?,
    ];
    let result = journal.append_runtime_admission_batch(
        &events,
        &hostile,
        crate::types::DurabilityProfile::Strict,
    );
    require(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        format_args!("{result:?}"),
    )?;

    assert_no_rows(
        hostile.run(),
        &journal.events_for_run(hostile.run())?,
        journal.run_inputs(hostile.run())?.as_ref(),
    );

    let key = crate::keys::run_header_key(hostile.run())?;
    let raw = journal.run_inputs.get(key)?;
    require(raw.is_none(), "raw row unexpectedly written")?;

    let seq_key = crate::keys::run_event_key(hostile.run(), EventSeq::new(0))?;
    let raw_event = journal.events.get(seq_key.as_slice())?;
    require(raw_event.is_none(), "raw event unexpectedly written")?;
    Ok(())
}

#[test]
fn c_queued_enqueue_rejects_self_inconsistent_digest_before_queue_mutation() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(8, 8, StorageLimits::DEFAULT)?;

    let valid = record(803, Box::from([(SlotIdx::new(0), SlotValue::I64(11))]))?;
    let hostile = hostile_record(&valid, SlotValue::I64(22))?;

    let events = vec![
        accepted(&hostile, 0, hostile.workflow_digest()),
        receipt(&hostile, 1)?,
    ];
    let counts_before = queue.pending_profile_counts()?;
    let state_before = format!("{queue:?}");
    let result = queue.enqueue_journaled_admission_batch(events, hostile.clone());
    require(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        format_args!("{result:?}"),
    )?;

    let counts_after = queue.pending_profile_counts()?;
    assert_rejected_queue(
        counts_before,
        counts_after,
        &state_before,
        &format!("{queue:?}"),
        0,
    );

    let flush_result = queue.flush_batch_durable(&journal)?;
    assert_empty_flush(flush_result);
    assert_no_rows(
        hostile.run(),
        &journal.events_for_run(hostile.run())?,
        journal.run_inputs(hostile.run())?.as_ref(),
    );
    let key = crate::keys::run_header_key(hostile.run())?;
    let raw = journal.run_inputs.get(key)?;
    require(raw.is_none(), "unexpected stored row")?;
    Ok(())
}

#[test]
fn c2_queued_enqueue_with_preloaded_valid_batch_rejects_hostile() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(8, 8, StorageLimits::DEFAULT)?;

    let valid = record(804, Box::from([(SlotIdx::new(0), SlotValue::I64(11))]))?;
    let valid_events = vec![
        accepted(&valid, 0, valid.workflow_digest()),
        receipt(&valid, 1)?,
    ];
    queue.enqueue_journaled_admission_batch(valid_events.clone(), valid.clone())?;

    let hostile = hostile_record(
        &record(805, Box::from([(SlotIdx::new(0), SlotValue::I64(11))]))?,
        SlotValue::I64(22),
    )?;
    let hostile_events = vec![
        accepted(&hostile, 0, hostile.workflow_digest()),
        receipt(&hostile, 1)?,
    ];
    let counts_before = queue.pending_profile_counts()?;
    let state_before = format!("{queue:?}");
    let result = queue.enqueue_journaled_admission_batch(hostile_events, hostile.clone());
    require(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        format_args!("{result:?}"),
    )?;

    let counts_after = queue.pending_profile_counts()?;
    assert_rejected_queue(
        counts_before,
        counts_after,
        &state_before,
        &format!("{queue:?}"),
        2,
    );

    let report = queue.flush_batch_durable(&journal)?;
    assert_valid_flush(report, queue.pending_profile_counts()?);
    assert_valid_rows(
        &journal.events_for_run(valid.run())?,
        &valid_events,
        journal.run_inputs(valid.run())?.as_ref(),
        &valid,
    );
    assert_no_rows(
        hostile.run(),
        &journal.events_for_run(hostile.run())?,
        journal.run_inputs(hostile.run())?.as_ref(),
    );
    let hostile_key = crate::keys::run_header_key(hostile.run())?;
    let raw = journal.run_inputs.get(hostile_key)?;
    require(raw.is_none(), "unexpected stored row")?;
    Ok(())
}

#[test]
fn d_valid_record_commits_through_direct_api() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;

    let valid = record(806, Box::from([(SlotIdx::new(0), SlotValue::I64(42))]))?;
    let events = vec![
        accepted(&valid, 0, valid.workflow_digest()),
        receipt(&valid, 1)?,
    ];
    journal.append_runtime_admission_batch(
        &events,
        &valid,
        crate::types::DurabilityProfile::Strict,
    )?;

    assert_valid_rows(
        &journal.events_for_run(valid.run())?,
        &events,
        journal.run_inputs(valid.run())?.as_ref(),
        &valid,
    );
    Ok(())
}

#[test]
fn d2_valid_record_commits_through_queued_api() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(8, 8, StorageLimits::DEFAULT)?;

    let valid = record(807, Box::from([(SlotIdx::new(0), SlotValue::I64(42))]))?;
    let events = vec![
        accepted(&valid, 0, valid.workflow_digest()),
        receipt(&valid, 1)?,
    ];
    queue.enqueue_journaled_admission_batch(events, valid.clone())?;
    let report = queue.flush_batch_durable(&journal)?;
    assert_valid_flush(report, queue.pending_profile_counts()?);

    assert_valid_rows(
        &journal.events_for_run(valid.run())?,
        &[
            accepted(&valid, 0, valid.workflow_digest()),
            receipt(&valid, 1)?,
        ],
        journal.run_inputs(valid.run())?.as_ref(),
        &valid,
    );
    Ok(())
}

#[test]
fn e_duplicate_slots_surfaces_input_schema_mismatch() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;

    let valid = record(808, Box::from([(SlotIdx::new(0), SlotValue::I64(11))]))?;
    let duplicate = duplicate_slot_record(&valid)?;

    let events = vec![
        accepted(&duplicate, 0, duplicate.workflow_digest()),
        receipt(&duplicate, 1)?,
    ];
    let result = journal.append_runtime_admission_batch(
        &events,
        &duplicate,
        crate::types::DurabilityProfile::Strict,
    );
    require(
        matches!(result, Err(JournalError::InputSchemaMismatch)),
        format_args!("{result:?}"),
    )?;
    assert_no_rows(
        duplicate.run(),
        &journal.events_for_run(duplicate.run())?,
        journal.run_inputs(duplicate.run())?.as_ref(),
    );
    Ok(())
}

#[test]
fn g_atomic_apis_reject_unbudgeted_unbound_and_unverified_authority_without_mutation() -> TestResult
{
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(8, 8, StorageLimits::DEFAULT)?;
    let artifact = artifact()?;
    for variant in 0u8..3 {
        let index = usize::from(variant);
        let run = RunId::new(
            810u64
                .checked_add(u64::try_from(index)?)
                .ok_or("run id overflow")?,
        );
        let inputs = record(
            run.get(),
            Box::from([(SlotIdx::new(0), SlotValue::I64(42))]),
        )?;
        let admission = match variant {
            0 => unbudgeted_receipt(&inputs, 1),
            1 => deficient_budget_receipt(
                &inputs,
                1,
                RunInputBinding::LegacyUnbound,
                RunPolicyPin::Pinned(artifact.policy_digest),
            )?,
            _ => deficient_budget_receipt(
                &inputs,
                1,
                RunInputBinding::Digest(inputs.input_digest()),
                RunPolicyPin::Unverified,
            )?,
        };
        let events = vec![accepted(&inputs, 0, inputs.workflow_digest()), admission];
        let result = journal.append_runtime_admission_batch(
            &events,
            &inputs,
            crate::types::DurabilityProfile::Strict,
        );
        require(
            matches!(result, Err(JournalError::AdmissionRequired)),
            format_args!("{result:?}"),
        )?;
        assert_no_rows(
            inputs.run(),
            &journal.events_for_run(inputs.run())?,
            journal.run_inputs(inputs.run())?.as_ref(),
        );

        let queue_before = format!("{queue:?}");
        let queued = queue.enqueue_journaled_admission_batch(events, inputs.clone());
        require(
            matches!(queued, Err(JournalError::AdmissionRequired)),
            format_args!("{queued:?}"),
        )?;
        assert_missing_authority_queue(
            queue.pending_profile_counts()?,
            &format!("{queue:?}"),
            &queue_before,
        );
        assert_no_rows(
            inputs.run(),
            &journal.events_for_run(inputs.run())?,
            journal.run_inputs(inputs.run())?.as_ref(),
        );
    }
    Ok(())
}

#[test]
fn f_cold_reopen_recovers_valid_admitted_run_inputs() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let path = dir.path().to_owned();

    let valid = record(809, Box::from([(SlotIdx::new(0), SlotValue::I64(42))]))?;
    let submission = crate::RunSubmission::new(
        crate::WorkflowSourceRecord {
            digest: valid.source_digest(),
            source: b"atomic admission retained source".to_vec(),
        },
        artifact()?,
        valid.clone(),
        crate::RunHeaderRecord {
            run: valid.run(),
            workflow_id: vb_core::WorkflowId::new(0),
            compiled_digest: valid.workflow_digest(),
            status: 0,
            accepted_at_ms: 123,
        },
    )?;
    journal.commit_run_submission(&submission, RuntimePolicy::Strict)?;

    drop(journal);
    let reopened = FjallJournal::open(&path, None)?;

    let mut issued = artifact()?;
    issued.accepted_at_seq = EventSeq::new(1);
    crate::admission::bind_artifact_digest(&mut issued)?;
    let valid = RunInputsRecord::new(
        valid.run(),
        issued.digest,
        valid.source_digest(),
        &workflow()?,
        valid.inputs().to_vec().into_boxed_slice(),
    )?;
    require(
        reopened.compiled_ir(valid.artifact_digest())?.is_some(),
        "missing compiled artifact after reopen",
    )?;
    let durable_events = reopened.events_for_run(valid.run())?;
    require(!durable_events.is_empty(), "missing durable events")?;

    let admission = crate::recovery::replay::recover_run_admission_from_events(&durable_events)
        .ok_or("admission recovery failed")?;
    let workflow = workflow()?;
    assert_recovered_admission(
        &admission,
        &valid,
        &issued,
        &AggregateResourceBudget::from_workflow(&workflow)?,
    );
    let retained = reopened.retained_run_inputs_for_recovery(
        valid.run(),
        valid.artifact_digest(),
        &workflow,
    )?;
    match retained {
        Some(RetainedRunInputs::Scalar(record)) => {
            assert_recovered_inputs(
                &record,
                &valid,
                compute_input_digest(record.inputs())?,
                &workflow,
            );
            let admission_event = durable_events
                .iter()
                .find(|e| matches!(e, JournalEvent::RunAdmissionBudget { .. }))
                .ok_or("no admission event in durable state")?;
            record.validate_admission(admission_event)?;
            record.validate_workflow(&workflow)?;

            let admitted = reopened.admitted_run_inputs(
                valid.run(),
                valid.artifact_digest(),
                &workflow,
                admission_event,
            )?;
            match admitted {
                Some(RetainedRunInputs::Scalar(admitted_record)) => {
                    assert_recovered_inputs(
                        &admitted_record,
                        &valid,
                        compute_input_digest(admitted_record.inputs())?,
                        &workflow,
                    );
                }
                other => {
                    return Err(format!("expected scalar retained inputs, got {other:?}").into());
                }
            }
        }
        other => return Err(format!("expected scalar retained inputs, got {other:?}").into()),
    }
    Ok(())
}
