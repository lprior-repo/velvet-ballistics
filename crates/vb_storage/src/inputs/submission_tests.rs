use super::*;
use crate::test_checks::require;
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
        require(keyspace.is_empty()?, "expected empty keyspace")?;
    }
    Ok(())
}

fn assert_submission(retained: &RunInputsRecord, events: &[JournalEvent], policy: RuntimePolicy) {
    assert_eq!(retained.run(), RunId::new(7), "{policy:?}");
    assert_eq!(
        retained.inputs(),
        &[(SlotIdx::new(0), SlotValue::I64(73))],
        "{policy:?}"
    );
    if policy == RuntimePolicy::Relaxed {
        assert_eq!(events, &[], "relaxed submission wrote events");
    } else {
        assert_eq!(events.len(), 4, "{policy:?}");
        assert_eq!(
            events.get(3),
            Some(&JournalEvent::RunBudgetOriginEvent {
                run: RunId::new(7),
                seq: EventSeq::new(3),
                started_millis: 123,
            }),
            "{policy:?}"
        );
    }
}

#[track_caller]
fn assert_submission_rows(
    events: &[JournalEvent],
    inputs: Option<&RunInputsRecord>,
    expected_events: &[JournalEvent],
    expected_inputs: Option<&RunInputsRecord>,
) {
    assert_eq!(events, expected_events);
    assert_eq!(inputs, expected_inputs);
}

fn assert_relaxed_history(events: &[JournalEvent]) {
    assert_eq!(events, &[], "relaxed submission persisted journal history");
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
        require(
            matches!(
                journal.commit_run_submission(&submission, policy),
                Err(JournalError::Fjall(_))
            ),
            "expected JournalError::Fjall",
        )?;
        assert_empty(&journal)?;
        journal.commit_run_submission(&submission, policy)?;
        let retained = journal.run_inputs(RunId::new(7))?.ok_or("missing inputs")?;
        require(
            journal.compiled_ir(retained.artifact_digest())?.is_some(),
            "missing compiled artifact",
        )?;
        require(
            journal.workflow_source(retained.source_digest())?.is_some(),
            "missing workflow source",
        )?;
        require(
            journal.run_header(retained.run())?.is_some(),
            "missing run header",
        )?;
        let events = journal.events_for_run(retained.run())?;
        assert_submission(&retained, &events, policy);
        if policy != RuntimePolicy::Relaxed {
            let decision_event = events
                .get(2)
                .ok_or("missing compatibility decision event")?;
            require(
                matches!(
                    decision_event,
                    JournalEvent::CompatibilityDecisionEvent { decision, .. }
                        if decision.class == crate::compat::CompatibilityClass::Identical
                            && decision.boundary == crate::compat::CompatBoundary::IrVersion
                ),
                "expected identical IR compatibility decision",
            )?;
        }
        require(
            journal.has_workflow_index_entry(crate::keys::index_workflow_key(
                vb_core::WorkflowId::new(0),
                retained.run(),
            )?)?,
            "missing workflow index entry",
        )?;
        require(
            journal.has_status_index_entry(crate::keys::index_status_key(
                crate::IndexStatusState::Submitted,
                123,
                retained.run(),
            )?)?,
            "missing submitted status index entry",
        )?;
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
    require(
        matches!(
            journal.append_runtime_admission_batch(
                &events,
                &inputs,
                crate::types::DurabilityProfile::Strict,
            ),
            Err(JournalError::Fjall(_))
        ),
        "expected JournalError::Fjall",
    )?;
    assert_submission_rows(
        &journal.events_for_run(run)?,
        journal.run_inputs(run)?.as_ref(),
        &[],
        None,
    );

    journal.append_runtime_admission_batch(
        &events,
        &inputs,
        crate::types::DurabilityProfile::Strict,
    )?;
    assert_submission_rows(
        &journal.events_for_run(run)?,
        journal.run_inputs(run)?.as_ref(),
        &events,
        Some(&inputs),
    );
    Ok(())
}

#[test]
fn future_major_ir_version_is_rejected_before_any_write() -> TestResult {
    for policy in [RuntimePolicy::Journaled, RuntimePolicy::Strict] {
        let directory = tempfile::tempdir()?;
        let journal = FjallJournal::open(directory.path(), None)?;
        let submission =
            submission_with_version(policy, 5, crate::compat::SchemaVersion::new(3, 0, 0))?;
        require(
            matches!(
                journal.commit_run_submission(&submission, policy),
                Err(JournalError::ArtifactVersionIncompatible { .. })
            ),
            "expected JournalError::ArtifactVersionIncompatible",
        )?;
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
    assert_relaxed_history(&journal.events_for_run(RunId::new(7))?);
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
        require(
            matches!(
                journal.commit_run_submission(&submission(policy, 99)?, policy),
                Err(JournalError::RunAlreadyExists)
            ),
            "expected JournalError::RunAlreadyExists",
        )?;
        assert_submission_rows(
            &journal.events_for_run(RunId::new(7))?,
            journal.run_inputs(RunId::new(7))?.as_ref(),
            &events_before,
            before.as_ref(),
        );
    }
    Ok(())
}

#[test]
fn journaled_artifact_cannot_be_committed_as_strict_or_relaxed() -> TestResult {
    let directory = tempfile::tempdir()?;
    let journal = FjallJournal::open(directory.path(), None)?;
    let submission = submission(RuntimePolicy::Journaled, 1)?;
    require(
        matches!(
            journal.commit_run_submission(&submission, RuntimePolicy::Strict),
            Err(JournalError::ArtifactMalformed)
        ),
        "expected JournalError::ArtifactMalformed",
    )?;
    assert_empty(&journal)?;
    require(
        matches!(
            journal.commit_run_submission(&submission, RuntimePolicy::Relaxed),
            Err(JournalError::ArtifactMalformed)
        ),
        "expected JournalError::ArtifactMalformed",
    )?;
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
    require(
        matches!(
            result,
            Err(JournalError::InvalidRunId { run }) if run == RunId::ZERO
        ),
        "expected JournalError::InvalidRunId",
    )?;
    Ok(())
}

#[test]
fn relaxed_submission_is_never_admitted_and_startup_discovery_skips_it() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let relaxed = submission(RuntimePolicy::Relaxed, 73)?;
    journal.commit_run_submission(&relaxed, RuntimePolicy::Relaxed)?;
    require(
        journal.run_header(RunId::new(7))?.is_some(),
        "relaxed submission keeps its run header",
    )?;
    use crate::journal::startup_discovery::StartupRunState;
    let mut visited = Vec::new();
    journal.try_for_each_startup_run_bounded(
        std::num::NonZeroUsize::new(64).ok_or("row limit")?,
        std::num::NonZeroUsize::new(1 << 20).ok_or("byte limit")?,
        |found| {
            visited.push((
                found.run,
                matches!(found.state, StartupRunState::NeverAdmitted),
            ));
            Ok::<(), JournalError>(())
        },
    )?;
    require(
        visited == [(RunId::new(7), true)],
        "startup discovery must report the relaxed run as never admitted",
    )?;
    Ok(())
}
