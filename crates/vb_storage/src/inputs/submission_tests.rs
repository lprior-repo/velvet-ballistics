use super::*;
use crate::{EventSeq, JournalEvent, RunHeaderRecord, WorkflowSourceRecord};
use vb_core::RuntimePolicy;

type TestResult = Result<(), Box<dyn std::error::Error>>;

pub(super) fn submission(
    policy: RuntimePolicy,
    value: i64,
) -> Result<RunSubmission, Box<dyn std::error::Error>> {
    submission_with_version(policy, value, crate::compat::CURRENT_IR_VERSION)
}

fn submission_with_version(
    policy: RuntimePolicy,
    value: i64,
    version: crate::compat::SchemaVersion,
) -> Result<RunSubmission, Box<dyn std::error::Error>> {
    let workflow = super::tests::workflow()?;
    let mut artifact = crate::admission::prepare_compiled_artifact(&workflow, policy, &[])?;
    artifact.artifact_version = version;
    crate::admission::bind_artifact_digest(&mut artifact)?;
    let source = b"original source fixture".to_vec();
    let digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
    let inputs = RunInputsRecord::new(
        RunId::new(7),
        artifact.digest,
        digest,
        &workflow,
        Box::from([(SlotIdx::new(0), SlotValue::I64(value))]),
    )?;
    Ok(RunSubmission::new(
        WorkflowSourceRecord { digest, source },
        artifact,
        inputs,
        RunHeaderRecord {
            run: RunId::new(7),
            workflow_id: vb_core::WorkflowId::new(0),
            compiled_digest: workflow.digest(),
            status: 0,
            accepted_at_ms: 123,
        },
    )?)
}

pub(super) fn assert_empty(journal: &FjallJournal) -> TestResult {
    for keyspace in [
        &journal.workflow_source,
        &journal.compiled_ir,
        &journal.run_header,
        &journal.run_inputs,
        &journal.events,
        &journal.index_status,
        &journal.index_workflow,
    ] {
        assert!(keyspace.is_empty()?);
    }
    Ok(())
}

#[test]
fn injected_atomic_commit_failure_exposes_no_record_or_index_and_retry_succeeds() -> TestResult {
    for policy in [
        RuntimePolicy::Relaxed,
        RuntimePolicy::Journaled,
        RuntimePolicy::Strict,
    ] {
        let directory = tempfile::tempdir()?;
        let journal = FjallJournal::open(directory.path(), None)?;
        let submission = submission(policy, 73)?;
        journal.fail_next_batch_commit_for_test();
        assert!(matches!(
            journal.commit_run_submission(&submission, policy),
            Err(JournalError::Fjall(_))
        ));
        assert_empty(&journal)?;
        journal.commit_run_submission(&submission, policy)?;
        let retained = journal.run_inputs(RunId::new(7))?.ok_or("missing inputs")?;
        assert_eq!(retained.inputs(), [(SlotIdx::new(0), SlotValue::I64(73))]);
        assert!(journal.compiled_ir(retained.artifact_digest())?.is_some());
        assert!(journal.workflow_source(retained.source_digest())?.is_some());
        assert!(journal.run_header(retained.run())?.is_some());
        let expected_event_count = if policy == RuntimePolicy::Relaxed {
            0
        } else {
            4
        };
        let events = journal.events_for_run(retained.run())?;
        assert_eq!(events.len(), expected_event_count);
        if policy != RuntimePolicy::Relaxed {
            let decision_event = events
                .get(2)
                .ok_or("missing compatibility decision event")?;
            assert!(matches!(
                decision_event,
                JournalEvent::CompatibilityDecisionEvent { decision, .. }
                    if decision.class == crate::compat::CompatibilityClass::Identical
                        && decision.boundary == crate::compat::CompatBoundary::IrVersion
            ));
            assert!(matches!(
                events.get(3),
                Some(JournalEvent::RunBudgetOriginEvent {
                    run,
                    seq,
                    started_millis
                }) if *run == RunId::new(7)
                    && *seq == EventSeq::new(3)
                    && *started_millis == 123
            ));
        }
        assert!(
            journal.has_workflow_index_entry(crate::keys::index_workflow_key(
                vb_core::WorkflowId::new(0),
                retained.run()
            )?)?
        );
        assert!(
            journal.has_status_index_entry(crate::keys::index_status_key(
                crate::IndexStatusState::Submitted,
                123,
                retained.run()
            )?)?
        );
    }
    Ok(())
}

#[test]
fn failed_runtime_admission_batch_publishes_neither_event_nor_inputs() -> TestResult {
    let directory = tempfile::tempdir()?;
    let journal = FjallJournal::open(directory.path(), None)?;
    let workflow = super::tests::workflow()?;
    let artifact =
        crate::admission::prepare_compiled_artifact(&workflow, RuntimePolicy::Strict, &[])?;
    let run = RunId::new(91);
    let inputs = RunInputsRecord::new(
        run,
        artifact.digest,
        workflow.digest(),
        &workflow,
        Box::from([(SlotIdx::new(0), SlotValue::I64(73))]),
    )?;
    let events = [
        JournalEvent::RunAccepted {
            run,
            seq: crate::EventSeq::new(0),
            workflow: workflow.digest(),
        },
        JournalEvent::RunAdmissionBudget {
            run,
            seq: crate::EventSeq::new(1),
            artifact_digest: artifact.digest,
            input_digest: crate::RunInputBinding::Digest(inputs.input_digest()),
            policy_pin: crate::RunPolicyPin::Pinned(artifact.policy_digest),
            granted_capabilities: vb_core::CapabilitySet::empty(),
            policy: RuntimePolicy::Strict,
            budget: vb_core::AggregateResourceBudget::from_workflow(&workflow)?,
        },
    ];

    journal.fail_next_batch_commit_for_test();
    assert!(matches!(
        journal.append_runtime_admission_batch(
            &events,
            &inputs,
            crate::types::DurabilityProfile::Strict,
        ),
        Err(JournalError::Fjall(_))
    ));
    assert!(journal.events_for_run(run)?.is_empty());
    assert!(journal.run_inputs(run)?.is_none());

    journal.append_runtime_admission_batch(
        &events,
        &inputs,
        crate::types::DurabilityProfile::Strict,
    )?;
    assert_eq!(journal.events_for_run(run)?, events);
    assert_eq!(journal.run_inputs(run)?, Some(inputs));
    Ok(())
}

#[test]
fn future_major_ir_version_is_rejected_before_any_write() -> TestResult {
    for policy in [RuntimePolicy::Journaled, RuntimePolicy::Strict] {
        let directory = tempfile::tempdir()?;
        let journal = FjallJournal::open(directory.path(), None)?;
        let submission =
            submission_with_version(policy, 5, crate::compat::SchemaVersion::new(3, 0, 0))?;
        assert!(matches!(
            journal.commit_run_submission(&submission, policy),
            Err(JournalError::ArtifactVersionIncompatible { .. })
        ));
        assert_empty(&journal)?;
    }
    let directory = tempfile::tempdir()?;
    let journal = FjallJournal::open(directory.path(), None)?;
    let submission = submission_with_version(
        RuntimePolicy::Relaxed,
        5,
        crate::compat::SchemaVersion::new(3, 0, 0),
    )?;
    journal.commit_run_submission(&submission, RuntimePolicy::Relaxed)?;
    assert_eq!(journal.events_for_run(RunId::new(7))?.len(), 0);
    Ok(())
}

#[test]
fn colliding_run_cannot_replace_retained_input_or_existing_admission() -> TestResult {
    for policy in [
        RuntimePolicy::Relaxed,
        RuntimePolicy::Journaled,
        RuntimePolicy::Strict,
    ] {
        let directory = tempfile::tempdir()?;
        let journal = FjallJournal::open(directory.path(), None)?;
        journal.commit_run_submission(&submission(policy, 19)?, policy)?;
        let before = journal.run_inputs(RunId::new(7))?;
        let events_before = journal.events_for_run(RunId::new(7))?;
        assert!(matches!(
            journal.commit_run_submission(&submission(policy, 99)?, policy),
            Err(JournalError::RunAlreadyExists)
        ));
        assert_eq!(journal.run_inputs(RunId::new(7))?, before);
        assert_eq!(journal.events_for_run(RunId::new(7))?, events_before);
    }
    Ok(())
}

#[test]
fn journaled_artifact_cannot_be_committed_as_strict_or_relaxed() -> TestResult {
    let directory = tempfile::tempdir()?;
    let journal = FjallJournal::open(directory.path(), None)?;
    let submission = submission(RuntimePolicy::Journaled, 1)?;
    assert!(matches!(
        journal.commit_run_submission(&submission, RuntimePolicy::Strict),
        Err(JournalError::ArtifactMalformed)
    ));
    assert_empty(&journal)?;
    assert!(matches!(
        journal.commit_run_submission(&submission, RuntimePolicy::Relaxed),
        Err(JournalError::ArtifactMalformed)
    ));
    assert_empty(&journal)?;
    Ok(())
}

#[test]
fn submission_new_rejects_zero_run_id_from_deserialized_inputs() -> TestResult {
    let workflow = super::tests::workflow()?;
    let artifact =
        crate::admission::prepare_compiled_artifact(&workflow, RuntimePolicy::Strict, &[])?;
    let source = b"zero run id source".to_vec();
    let source_digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
    let valid = RunInputsRecord::new(
        RunId::new(7),
        artifact.digest,
        source_digest,
        &workflow,
        Box::from([(SlotIdx::new(0), SlotValue::I64(1))]),
    )?;
    let mut zero_inputs = valid;
    zero_inputs.run = RunId::ZERO;
    let result = RunSubmission::new(
        WorkflowSourceRecord {
            digest: source_digest,
            source,
        },
        artifact,
        zero_inputs,
        RunHeaderRecord {
            run: RunId::ZERO,
            workflow_id: vb_core::WorkflowId::new(0),
            compiled_digest: workflow.digest(),
            status: 0,
            accepted_at_ms: 123,
        },
    );
    assert!(matches!(
        result,
        Err(JournalError::InvalidRunId { run }) if run == RunId::ZERO
    ));
    Ok(())
}
