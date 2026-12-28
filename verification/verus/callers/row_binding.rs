const CALLS: [&str; 1] = ["row_binding::bound"];
#[path = "crates/vb_storage/src/blobs.rs"]
mod blobs {
fn validate_blob_read(
    requested_digest: [u8; crate::constants::DIGEST_BYTES],
    record: &BlobRecord,
) -> Result<(), JournalError> {
    let identity = record.digest == requested_digest;
    let content = identity
        && crate::journal::verify_content_digest(record.bytes.as_slice(), &requested_digest)
            .is_ok();
    if crate::row_binding::bound(identity, content) {
        Ok(())
    } else {
        Err(JournalError::PayloadDigestMismatch)
    }
}
}
#[path = "crates/vb_storage/src/journal/source.rs"]
mod source {
fn validate_workflow_source_read(
    requested_digest: vb_core::WorkflowDigest,
    record: &WorkflowSourceRecord,
) -> Result<(), JournalError> {
    let expected = requested_digest.as_bytes();
    let identity = record.digest.as_bytes() == expected;
    let content = identity && verify_content_digest(record.source.as_slice(), &expected).is_ok();
    if crate::row_binding::bound(identity, content) {
        Ok(())
    } else {
        Err(JournalError::PayloadDigestMismatch)
    }
}
fn validate_compiled_ir_read(
    requested_digest: vb_core::WorkflowDigest,
    record: &CompiledIrRecord,
) -> Result<(), JournalError> {
    let identity = record.digest.as_bytes() == requested_digest.as_bytes();
    let verified = identity
        .then(|| verify_compiled_ir_record_digest(record))
        .transpose()?;
    if crate::row_binding::bound(identity, verified.is_some()) {
        Ok(())
    } else {
        Err(JournalError::PayloadDigestMismatch)
    }
}
}
#[path = "crates/vb_storage/src/inputs/submission.rs"]
mod submission {
impl RunSubmission {
    fn validate_workflow_binding(
        &self,
        workflow: &vb_core::CompiledWorkflow,
    ) -> Result<(), JournalError> {
        let inputs = self.inputs.validate_workflow(workflow);
        let policy = inputs.is_ok()
            && crate::admission::compute_policy_digest(workflow)? == self.artifact.policy_digest;
        if !crate::row_binding::bound(inputs.is_ok(), policy) {
            inputs?;
            return Err(JournalError::PayloadDigestMismatch);
        }
        Ok(())
    }
}
}
#[path = "crates/vb_storage/src/codec/payload.rs"]
mod endpoint_check_digest {
fn check_digest(
    payload: &[u8],
    expected: &[u8; DIGEST_BYTES],
    hash: impl FnOnce(&[u8]) -> blake3::Hash,
) -> Result<(), Refusal> {
    if hash(payload).as_bytes() == expected {
        Ok(())
    } else {
        Err(Refusal::Digest)
    }
}
}
