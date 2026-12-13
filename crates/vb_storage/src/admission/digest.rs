use super::AcceptedArtifact;
use crate::error::JournalError;

pub(crate) fn zero_workflow_digest() -> vb_core::WorkflowDigest {
    vb_core::WorkflowDigest::from_bytes([0u8; 32])
}

pub fn accepted_artifact_digest(
    artifact: &AcceptedArtifact,
) -> Result<vb_core::WorkflowDigest, JournalError> {
    let mut canonical = artifact.clone();
    let zero = zero_workflow_digest();
    canonical.digest = zero;
    canonical.verification.digest = zero;
    let bytes = postcard::to_allocvec(&canonical).map_err(JournalError::PostcardEncodeFailed)?;
    Ok(vb_core::WorkflowDigest::from_bytes(
        blake3::hash(&bytes).into(),
    ))
}

pub(crate) fn bind_artifact_digest(artifact: &mut AcceptedArtifact) -> Result<(), JournalError> {
    let digest = accepted_artifact_digest(artifact)?;
    artifact.digest = digest;
    artifact.verification.digest = digest;
    Ok(())
}
pub fn compute_policy_digest(
    workflow: &vb_core::CompiledWorkflow,
) -> Result<vb_core::WorkflowDigest, JournalError> {
    let bound = resource_contract_policy_bytes_bound();
    let mut contract_bytes: Vec<u8> = vec![0u8; bound];
    let used_len = match postcard::to_slice(&workflow.resource_contract(), &mut contract_bytes)
        .map_err(JournalError::Encode)
    {
        Ok(used) => used.len(),
        Err(_) => {
            let parts = workflow.to_parts();
            postcard::to_slice(&parts.resource_contract, &mut contract_bytes)
                .map_err(JournalError::Encode)?
                .len()
        }
    };
    contract_bytes.truncate(used_len);
    let hash = blake3::hash(&contract_bytes);
    Ok(vb_core::WorkflowDigest::from_bytes(*hash.as_bytes()))
}

#[must_use]
pub(crate) const fn resource_contract_policy_bytes_bound() -> usize {
    const U16_FIELDS: usize = 7;
    const U8_FIELDS: usize = 1;
    const U64_FIELDS: usize = 3;
    const U32_FIELDS: usize = 6;
    const BOOL_FIELDS: usize = 1;
    const HEADROOM: usize = 32;

    const U16_VARINT_MAX: usize = 3;
    const U8_RAW_MAX: usize = 1;
    const U64_VARINT_MAX: usize = 10;
    const U32_VARINT_MAX: usize = 5;

    U16_FIELDS * U16_VARINT_MAX
        + U8_FIELDS * U8_RAW_MAX
        + U64_FIELDS * U64_VARINT_MAX
        + U32_FIELDS * U32_VARINT_MAX
        + BOOL_FIELDS
        + HEADROOM
}
