use super::*;
use crate::test_checks::{compare, require};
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

fn hostile_record(
    valid: &RunInputsRecord,
    mutated_value: SlotValue,
) -> Result<RunInputsRecord, Box<dyn std::error::Error>> {
    let valid_bytes = postcard::to_allocvec(valid)?;
    let mut carrier: InputsCarrier = postcard::from_bytes(&valid_bytes)?;

    let roundtrip_bytes = postcard::to_allocvec(&carrier)?;
    compare(roundtrip_bytes, valid_bytes)?;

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

#[test]
fn a_hostile_decoded_record_carries_mismatched_input_digest() -> TestResult {
    let valid = record(801, Box::from([(SlotIdx::new(0), SlotValue::I64(11))]))?;
    let hostile = hostile_record(&valid, SlotValue::I64(22))?;

    compare(hostile.run(), valid.run())?;
    compare(hostile.artifact_digest(), valid.artifact_digest())?;
    compare(hostile.workflow_digest(), valid.workflow_digest())?;
    compare(hostile.source_digest(), valid.source_digest())?;
    compare(hostile.input_digest(), valid.input_digest())?;
    compare(hostile.inputs(), &[(SlotIdx::new(0), SlotValue::I64(22))])?;

    let recomputed = compute_input_digest(hostile.inputs())?;
    require(
        recomputed != hostile.input_digest(),
        "modified input did not change digest",
    )?;
    require(
        recomputed != valid.input_digest(),
        "modified input did not change digest",
    )?;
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

    require(
        journal.events_for_run(hostile.run())?.is_empty(),
        "unexpected persisted events",
    )?;
    compare(journal.run_inputs(hostile.run())?, None)?;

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
    compare(counts_before, counts_after)?;
    let state_after = format!("{queue:?}");
    compare(state_before, state_after)?;

    let flush_result = queue.flush_batch_durable(&journal)?;
    compare((flush_result.drained, flush_result.written), (0, 0))?;
    require(
        journal.events_for_run(hostile.run())?.is_empty(),
        "unexpected persisted events",
    )?;
    compare(journal.run_inputs(hostile.run())?, None)?;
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
    compare(counts_before, counts_after)?;
    let state_after = format!("{queue:?}");
    compare(state_before, state_after)?;

    let report = queue.flush_batch_durable(&journal)?;
    compare((report.drained, report.written), (2, 2))?;
    compare(journal.events_for_run(valid.run())?, valid_events)?;
    compare(journal.run_inputs(valid.run())?, Some(valid))?;
    require(
        journal.events_for_run(hostile.run())?.is_empty(),
        "unexpected persisted events",
    )?;
    compare(journal.run_inputs(hostile.run())?, None)?;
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

    compare(journal.events_for_run(valid.run())?, events)?;
    compare(journal.run_inputs(valid.run())?, Some(valid))?;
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
    compare((report.drained, report.written), (2, 2))?;

    compare(
        journal.events_for_run(valid.run())?,
        vec![
            accepted(&valid, 0, valid.workflow_digest()),
            receipt(&valid, 1)?,
        ],
    )?;
    compare(journal.run_inputs(valid.run())?, Some(valid))?;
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
    require(
        journal.events_for_run(duplicate.run())?.is_empty(),
        "unexpected persisted events",
    )?;
    compare(journal.run_inputs(duplicate.run())?, None)?;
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
        require(
            journal.events_for_run(inputs.run())?.is_empty(),
            "unexpected persisted events",
        )?;
        compare(journal.run_inputs(inputs.run())?, None)?;

        let queue_before = format!("{queue:?}");
        let queued = queue.enqueue_journaled_admission_batch(events, inputs.clone());
        require(
            matches!(queued, Err(JournalError::AdmissionRequired)),
            format_args!("{queued:?}"),
        )?;
        compare(queue.pending_profile_counts()?.journaled, 0)?;
        compare(format!("{queue:?}"), queue_before)?;
        require(
            journal.events_for_run(inputs.run())?.is_empty(),
            "unexpected persisted events",
        )?;
        compare(journal.run_inputs(inputs.run())?, None)?;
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
    compare(
        admission.input_digest,
        RunInputBinding::Digest(valid.input_digest()),
    )?;
    compare(admission.artifact_digest, valid.artifact_digest())?;
    compare(admission.run_id, valid.run())?;

    let workflow = workflow()?;
    let retained = reopened.retained_run_inputs_for_recovery(
        valid.run(),
        valid.artifact_digest(),
        &workflow,
    )?;
    match retained {
        Some(RetainedRunInputs::Scalar(record)) => {
            compare(&record, &valid)?;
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
                    compare(&admitted_record, &valid)?;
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
