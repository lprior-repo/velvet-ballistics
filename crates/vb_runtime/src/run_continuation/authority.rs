use super::RunContinuationError;
use crate::admission::RunAdmission;
use crate::recovery::{
    RecoveredAdmissionContext, RecoveredAdmissionEvidence, hydrate_run_admission_from_events,
    validate_recovered_admission_evidence,
};
use core::num::NonZeroU16;
use vb_core::root_bundle::OwnedRootBundle;
use vb_core::{CompiledWorkflow, RunId, RuntimePolicy, WorkflowDigest};
use vb_storage::{AcceptedArtifact, EventSeq, JournalEvent, OwnedRunInputsRecordV1};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ContinuationExpected {
    pub run: RunId,
    pub artifact_digest: WorkflowDigest,
    pub source_digest: WorkflowDigest,
    pub policy: RuntimePolicy,
    pub run_attempt: NonZeroU16,
    pub prior_seq: EventSeq,
}

pub struct ContinuationAuthority {
    pub(super) expected: ContinuationExpected,
    pub(super) workflow: CompiledWorkflow,
    pub(super) original: OwnedRootBundle,
    pub(super) input_digest: WorkflowDigest,
    pub(super) admission: RunAdmission,
    pub(super) contracts: Box<[vb_core::action::ActionContract]>,
    pub(super) run_started_millis: Option<u64>,
}

impl ContinuationAuthority {
    pub fn from_owned_record(
        record: &OwnedRunInputsRecordV1,
        durable_admission: &JournalEvent,
        artifact: &AcceptedArtifact,
        expected: ContinuationExpected,
    ) -> Result<Self, RunContinuationError> {
        validate_identities(record, artifact, expected)?;
        let workflow =
            vb_storage::admission::verify_accepted_artifact_for_policy(artifact, expected.policy)?;
        record.validate_admission(durable_admission)?;
        let original = record.restore(&workflow)?;
        let admission = validated_admission(durable_admission, artifact, expected, &workflow)?;
        Ok(Self {
            expected,
            workflow,
            original,
            input_digest: record.input_digest(),
            admission,
            contracts: artifact.action_contracts.clone(),
            run_started_millis: None,
        })
    }

    #[must_use]
    pub fn with_run_started_millis(mut self, started_millis: u64) -> Self {
        self.run_started_millis = Some(started_millis);
        self
    }
}

fn validated_admission(
    durable_admission: &JournalEvent,
    artifact: &AcceptedArtifact,
    expected: ContinuationExpected,
    workflow: &CompiledWorkflow,
) -> Result<RunAdmission, RunContinuationError> {
    let admission = hydrate_run_admission_from_events(std::slice::from_ref(durable_admission))
        .ok_or(RunContinuationError::Admission)?;
    validate_recovered_admission_evidence(RecoveredAdmissionEvidence {
        context: RecoveredAdmissionContext {
            run: expected.run,
            expected_workflow: workflow.digest(),
            runtime_policy: expected.policy,
        },
        admission: &admission,
        artifact,
        workflow,
    })?;
    Ok(admission)
}

fn validate_identities(
    record: &OwnedRunInputsRecordV1,
    artifact: &AcceptedArtifact,
    expected: ContinuationExpected,
) -> Result<(), RunContinuationError> {
    if record.run() != expected.run
        || record.artifact_digest() != expected.artifact_digest
        || artifact.digest != expected.artifact_digest
        || record.source_digest() != expected.source_digest
    {
        return Err(RunContinuationError::Identity);
    }
    Ok(())
}
