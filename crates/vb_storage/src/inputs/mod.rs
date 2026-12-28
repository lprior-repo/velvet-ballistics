#![forbid(unsafe_code)]

mod admission_binding;
mod digest;
mod owned;
mod retained_identity;
mod submission;
mod validation;

use crate::constants::{MAGIC_INDEX_RECORD, MAX_RUN_INPUT_BYTES};
use crate::{FjallJournal, JournalError, RecordKind, codec::EnforceKindParity};
pub use digest::{RunInputBinding, RunPolicyPin, compute_input_digest};
pub use owned::{OwnedInputError, OwnedRunInputsRecordV1, RetainedRunInputs};
pub use submission::{ExecutorCatalogSubmissionContext, RunSubmission};
use vb_core::{CompiledWorkflow, RunId, SlotIdx, SlotValue, WorkflowDigest};

pub fn prepare_scalar_inputs(
    workflow: &CompiledWorkflow,
    inputs: &[(SlotIdx, SlotValue)],
) -> Result<Vec<(SlotIdx, SlotValue)>, JournalError> {
    validation::prepare_inputs(workflow, inputs)
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RunInputsRecord {
    run: RunId,
    artifact_digest: WorkflowDigest,
    workflow_digest: WorkflowDigest,
    source_digest: WorkflowDigest,
    input_digest: WorkflowDigest,
    inputs: Box<[(SlotIdx, SlotValue)]>,
}

impl RunInputsRecord {
    pub fn new(
        run: RunId,
        artifact_digest: WorkflowDigest,
        source_digest: WorkflowDigest,
        workflow: &CompiledWorkflow,
        inputs: Box<[(SlotIdx, SlotValue)]>,
    ) -> Result<Self, JournalError> {
        crate::keys::run_header_key(run)?;
        let filled = validation::prepare_inputs(workflow, &inputs)?;
        validation::validate_inputs(workflow, &filled)?;
        Ok(Self {
            run,
            artifact_digest,
            workflow_digest: workflow.digest(),
            source_digest,
            input_digest: compute_input_digest(&filled)?,
            inputs: filled.into_boxed_slice(),
        })
    }

    pub const fn run(&self) -> RunId {
        self.run
    }
    pub const fn artifact_digest(&self) -> WorkflowDigest {
        self.artifact_digest
    }
    pub const fn workflow_digest(&self) -> WorkflowDigest {
        self.workflow_digest
    }
    pub const fn source_digest(&self) -> WorkflowDigest {
        self.source_digest
    }
    pub const fn input_digest(&self) -> WorkflowDigest {
        self.input_digest
    }
    pub fn inputs(&self) -> &[(SlotIdx, SlotValue)] {
        &self.inputs
    }

    pub fn validate_admission(&self, event: &crate::JournalEvent) -> Result<(), JournalError> {
        if compute_input_digest(&self.inputs)? != self.input_digest {
            return Err(JournalError::PayloadDigestMismatch);
        }
        match event {
            crate::JournalEvent::RunAdmissionBudget {
                run,
                artifact_digest,
                input_digest: RunInputBinding::Digest(input_digest),
                policy_pin: RunPolicyPin::Pinned(_),
                ..
            } if admission_binding::matches_record(
                self.run.get(),
                run.get(),
                *artifact_digest == self.artifact_digest,
                *input_digest == self.input_digest,
            ) =>
            {
                Ok(())
            }
            _ => Err(JournalError::PayloadDigestMismatch),
        }
    }

    pub fn validate_workflow(&self, workflow: &CompiledWorkflow) -> Result<(), JournalError> {
        let identity = self.workflow_digest == workflow.digest();
        let digest = identity && compute_input_digest(&self.inputs)? == self.input_digest;
        if !crate::input_projection::intact(identity, digest) {
            return Err(JournalError::PayloadDigestMismatch);
        }
        validation::validate_inputs(workflow, &self.inputs)
    }
}

pub(crate) fn validate_admission_inputs(
    events: &[crate::JournalEvent],
    inputs: &RunInputsRecord,
) -> Result<(), JournalError> {
    let mut admission = None;
    for event in events {
        if event.run_id() != inputs.run() {
            return Err(JournalError::InvalidEvent);
        }
        match event {
            crate::JournalEvent::RunAccepted { workflow, .. }
                if *workflow != inputs.workflow_digest() =>
            {
                return Err(JournalError::PayloadDigestMismatch);
            }
            crate::JournalEvent::RunAdmission { .. }
            | crate::JournalEvent::RunAdmissionBudget { .. }
                if admission.is_some() =>
            {
                return Err(JournalError::PayloadDigestMismatch);
            }
            crate::JournalEvent::RunAdmission { .. }
            | crate::JournalEvent::RunAdmissionBudget { .. } => admission = Some(event),
            _ => {}
        }
    }
    let recomputed = compute_input_digest(inputs.inputs())?;
    if recomputed != inputs.input_digest() {
        return Err(JournalError::PayloadDigestMismatch);
    }
    let admission = admission.ok_or(JournalError::AdmissionRequired)?;
    match admission {
        crate::JournalEvent::RunAdmissionBudget {
            input_digest: RunInputBinding::Digest(_),
            policy_pin: RunPolicyPin::Pinned(_),
            ..
        } => {}
        _ => return Err(JournalError::AdmissionRequired),
    }
    inputs.validate_admission(admission)
}

impl EnforceKindParity for RunInputsRecord {
    fn enforce_kind_parity(
        envelope: &crate::RecordEnvelope,
        value: &Self,
    ) -> Result<(), JournalError> {
        if envelope.record_kind != RecordKind::RunInputs.id() {
            return Err(JournalError::RecordKindPayloadMismatch {
                envelope_kind: envelope.record_kind,
                payload_kind: RecordKind::RunInputs.id(),
            });
        }
        let identity = crate::input_projection::owner_matches(envelope.sequence, value.run.get());
        let digest = identity && compute_input_digest(&value.inputs)? == value.input_digest;
        if !crate::input_projection::intact(identity, digest) {
            return Err(JournalError::PayloadDigestMismatch);
        }
        Ok(())
    }
}

impl FjallJournal {
    pub fn run_inputs(&self, run: RunId) -> Result<Option<RunInputsRecord>, JournalError> {
        let key = crate::keys::run_header_key(run)?;
        self.decode_optional_with(
            &self.run_inputs,
            &key,
            MAGIC_INDEX_RECORD,
            MAX_RUN_INPUT_BYTES,
            |_, record: &RunInputsRecord| {
                if crate::index_identity::same_owner(record.run.get(), run.get()) {
                    Ok(())
                } else {
                    Err(JournalError::WrongRun {
                        expected: run,
                        actual: record.run,
                    })
                }
            },
        )
    }
}

#[cfg(test)]
mod admission_commit_model_tests;
#[cfg(test)]
mod atomic_admission_digest_tests;
#[cfg(test)]
mod atomic_admission_review_tests;
#[cfg(test)]
mod power_loss;
#[cfg(test)]
mod receipt_tests;
#[cfg(test)]
mod submission_commit_model_tests;
#[cfg(test)]
mod submission_tests;
#[cfg(test)]
mod tests;
