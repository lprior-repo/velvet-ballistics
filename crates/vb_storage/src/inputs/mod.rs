#![forbid(unsafe_code)]
//! Artifact-bound typed inputs retained at the run submission boundary.

mod digest;
mod owned;
mod submission;
mod validation;

use crate::constants::{MAGIC_INDEX_RECORD, MAX_RUN_INPUT_BYTES};
use crate::{FjallJournal, JournalError, RecordKind, codec::EnforceKindParity};
pub use digest::{RunInputBinding, RunPolicyPin, compute_input_digest};
pub use owned::{OwnedInputError, OwnedRunInputsRecordV1, RetainedRunInputs};
pub use submission::{ExecutorCatalogSubmissionContext, RunSubmission};
use vb_core::{CompiledWorkflow, RunId, SlotIdx, SlotValue, WorkflowDigest};

/// Validate scalar admission values and fill defaults before any run effects.
pub fn prepare_scalar_inputs(
    workflow: &CompiledWorkflow,
    inputs: &[(SlotIdx, SlotValue)],
) -> Result<Vec<(SlotIdx, SlotValue)>, JournalError> {
    validation::prepare_inputs(workflow, inputs)
}

/// Immutable input mapping and its run, artifact, workflow and source identities.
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
    /// Constrains typed input mappings against the numeric workflow schema.
    ///
    /// Missing slots with a retained scalar default are filled before the
    /// input digest is computed, so defaults are part of admission identity.
    /// Missing required slots are rejected before any `RunAccepted` event.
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

    /// Run owning this mapping.
    pub const fn run(&self) -> RunId {
        self.run
    }
    /// Content-addressed accepted artifact.
    pub const fn artifact_digest(&self) -> WorkflowDigest {
        self.artifact_digest
    }
    /// Digest of the compiled numeric workflow.
    pub const fn workflow_digest(&self) -> WorkflowDigest {
        self.workflow_digest
    }
    /// BLAKE3 of original source bytes, for cold diagnostics only.
    pub const fn source_digest(&self) -> WorkflowDigest {
        self.source_digest
    }
    /// Canonical digest of the retained typed mapping.
    pub const fn input_digest(&self) -> WorkflowDigest {
        self.input_digest
    }
    /// Original validated typed values in supplied mapping order.
    pub fn inputs(&self) -> &[(SlotIdx, SlotValue)] {
        &self.inputs
    }

    /// Checks the normative admission receipt before using retained inputs for recovery.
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
            } if *run == self.run
                && *artifact_digest == self.artifact_digest
                && *input_digest == self.input_digest =>
            {
                Ok(())
            }
            _ => Err(JournalError::PayloadDigestMismatch),
        }
    }

    /// Revalidates retained input state against its bound executable workflow.
    pub fn validate_workflow(&self, workflow: &CompiledWorkflow) -> Result<(), JournalError> {
        if self.workflow_digest != workflow.digest()
            || compute_input_digest(&self.inputs)? != self.input_digest
        {
            return Err(JournalError::PayloadDigestMismatch);
        }
        validation::validate_inputs(workflow, &self.inputs)
    }
}

/// Validates retained input identity against the exact admission authority being committed.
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
        if envelope.sequence != value.run.get()
            || compute_input_digest(&value.inputs)? != value.input_digest
        {
            return Err(JournalError::PayloadDigestMismatch);
        }
        Ok(())
    }
}

impl FjallJournal {
    /// Reads retained inputs with envelope checksum and run identity validation.
    /// The consumer must validate the workflow and artifact binding before use.
    pub fn run_inputs(&self, run: RunId) -> Result<Option<RunInputsRecord>, JournalError> {
        let key = crate::keys::run_header_key(run)?;
        self.decode_optional_with(
            &self.run_inputs,
            &key,
            MAGIC_INDEX_RECORD,
            MAX_RUN_INPUT_BYTES,
            |_, record: &RunInputsRecord| {
                if record.run == run {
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
mod atomic_admission_digest_tests;
#[cfg(test)]
mod atomic_admission_review_tests;
#[cfg(test)]
mod receipt_tests;
#[cfg(test)]
mod submission_tests;
#[cfg(test)]
mod tests;
