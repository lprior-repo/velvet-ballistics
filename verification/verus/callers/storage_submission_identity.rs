const CALLS: [&str; 1] = ["storage_submission_identity::coherent"];

#[path = "crates/vb_storage/src/inputs/submission.rs"]
mod submission {
impl RunSubmission {
    fn validate_identities(&self) -> Result<(), JournalError> {
        crate::keys::run_header_key(self.header.run)?;
        let digest = crate::admission::accepted_artifact_digest(&self.artifact)?;
        if !storage_submission_identity::coherent(
            digest == self.artifact.digest,
            digest == self.artifact.verification.digest,
            digest == self.inputs.artifact_digest(),
            self.header.run == self.inputs.run(),
            self.header.compiled_digest == self.inputs.workflow_digest(),
            self.source.digest == self.inputs.source_digest(),
            self.artifact.source_digest == self.inputs.workflow_digest(),
        ) {
            return Err(JournalError::PayloadDigestMismatch);
        }
        Ok(())
    }
}
}
