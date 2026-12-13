#![forbid(unsafe_code)]

use crate::{CompiledIrRecord, error::JournalError, types::EventSeq};

use crate::journal::FjallJournal;
use vb_core::action::{ActionContract, Idempotency, RetrySafety, SideEffect};

#[path = "admission/proof.rs"]
mod proof;
pub use proof::{ProofFlag, VerificationProof, VerificationWarning};

#[path = "admission/payload_tag.rs"]
mod payload_tag;
pub use payload_tag::{PayloadTag, classify_accepted_artifact, is_strict_accepted_artifact_tag};

#[path = "admission/digest.rs"]
mod digest;
#[cfg(test)]
pub(crate) use digest::resource_contract_policy_bytes_bound;
pub use digest::{accepted_artifact_digest, compute_policy_digest};
pub(crate) use digest::{bind_artifact_digest, zero_workflow_digest};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AcceptedArtifact {
    pub digest: vb_core::WorkflowDigest,
    pub source_digest: vb_core::WorkflowDigest,
    pub policy_digest: vb_core::WorkflowDigest,
    pub ir: Vec<u8>,
    pub verification: VerificationProof,
    pub accepted_at_seq: EventSeq,
    pub required_capabilities: Box<[vb_core::capability::Capability]>,
    #[serde(default)]
    pub action_contracts: Box<[ActionContract]>,
    pub artifact_version: crate::compat::SchemaVersion,
}

#[path = "admission/verification.rs"]
pub(crate) mod verification;
pub use verification::{
    prepare_compiled_artifact, verify_accepted_artifact, verify_accepted_artifact_for_policy,
};

pub fn submit_artifact(
    journal: &FjallJournal,
    workflow: &vb_core::CompiledWorkflow,
    policy: vb_core::RuntimePolicy,
) -> Result<AcceptedArtifact, JournalError> {
    submit_artifact_with_contracts(journal, workflow, policy, &[])
}

pub fn submit_artifact_with_contracts(
    journal: &FjallJournal,
    workflow: &vb_core::CompiledWorkflow,
    policy: vb_core::RuntimePolicy,
    action_contracts: &[ActionContract],
) -> Result<AcceptedArtifact, JournalError> {
    let artifact = prepare_compiled_artifact(workflow, policy, action_contracts)?;
    submit_prepared_artifact(journal, artifact, policy)
}

pub(crate) fn submit_prepared_artifact(
    journal: &FjallJournal,
    artifact: AcceptedArtifact,
    policy: vb_core::RuntimePolicy,
) -> Result<AcceptedArtifact, JournalError> {
    if matches!(policy, vb_core::RuntimePolicy::Strict)
        && !is_strict_accepted_artifact_tag(classify_accepted_artifact(&artifact))
    {
        return Err(JournalError::ArtifactMalformed);
    }

    let stamped = crate::journal::artifact_acceptance::issue_next_artifact_sequence(
        journal, artifact, policy,
    )?;

    verify_artifact_persisted(journal, stamped.digest)?;
    Ok(stamped)
}

fn verify_artifact_persisted(
    journal: &FjallJournal,
    digest: vb_core::WorkflowDigest,
) -> Result<(), JournalError> {
    let stored = journal
        .compiled_ir(digest)
        .map_err(|e| JournalError::CompiledIrReadback(Box::new(e)))?;
    if stored.is_none() {
        return Err(JournalError::ArtifactMalformed);
    }
    Ok(())
}

fn required_capabilities_from_contracts(
    action_contracts: &[ActionContract],
) -> Result<Box<[vb_core::capability::Capability]>, JournalError> {
    let mut total = 0usize;
    for contract in action_contracts {
        total = total
            .checked_add(contract.required_capabilities.len())
            .ok_or(JournalError::ArtifactMalformed)?;
    }
    let mut required = Vec::new();
    required
        .try_reserve(total)
        .map_err(JournalError::AdmissionAllocationFailed)?;
    for contract in action_contracts {
        for capability in contract.required_capabilities.iter() {
            required.push(capability.clone());
        }
    }
    Ok(required.into_boxed_slice())
}

fn validate_idempotency_contracts(action_contracts: &[ActionContract]) -> Result<(), JournalError> {
    for contract in action_contracts {
        if !is_contract_idempotency_accepted(contract) {
            return Err(JournalError::ArtifactMalformed);
        }
    }
    Ok(())
}

fn is_contract_idempotency_accepted(contract: &ActionContract) -> bool {
    match (
        contract.side_effect,
        contract.retry_safety,
        contract.idempotency,
    ) {
        (SideEffect::None, _, _) => true,
        (_, RetrySafety::Unsafe, _) => false,
        (_, _, Idempotency::AtLeastOnceExternal | Idempotency::DeterministicPure) => false,
        (_, RetrySafety::Safe | RetrySafety::KeyRequired, Idempotency::IdempotentExternal) => true,
        _ => false,
    }
}

pub fn admit_compiled_artifact(
    journal: &FjallJournal,
    workflow: &vb_core::CompiledWorkflow,
) -> Result<vb_core::WorkflowDigest, JournalError> {
    let parts = workflow.to_parts();

    match workflow.ir_profile() {
        vb_core::workflow::WorkflowIrProfile::LegacyV2 => {
            vb_core::CompiledWorkflow::try_from_parts(parts.clone())
        }
        vb_core::workflow::WorkflowIrProfile::ConcurrentV3 => {
            vb_core::CompiledWorkflow::try_from_concurrent_parts(parts.clone())
        }
    }
    .map_err(JournalError::WorkflowReconstruction)?;

    let mut parts_for_hash = parts.clone();
    parts_for_hash.digest = vb_core::WorkflowDigest::from_bytes([0u8; 32]);
    let hash_bytes =
        postcard::to_allocvec(&parts_for_hash).map_err(JournalError::PostcardEncodeFailed)?;
    let computed = blake3::hash(&hash_bytes);
    if computed.as_bytes() != &workflow.digest().as_bytes() {
        return Err(JournalError::ArtifactChecksumMismatch);
    }

    let bytes = postcard::to_allocvec(&parts).map_err(JournalError::PostcardEncodeFailed)?;
    let digest = vb_core::WorkflowDigest::from_bytes(blake3::hash(&bytes).into());
    let record = CompiledIrRecord { digest, ir: bytes };
    journal.put_compiled_ir(&record)?;

    Ok(digest)
}

#[cfg(test)]
#[path = "admission/tests.rs"]
mod tests;
