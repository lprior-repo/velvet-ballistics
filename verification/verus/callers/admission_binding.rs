const CALLS: [&str; 1] = ["admission_binding::matches_record"];

#[path = "crates/vb_storage/src/inputs/mod.rs"]
mod scalar {
impl RunInputsRecord {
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
}
}

#[path = "crates/vb_storage/src/inputs/owned/record.rs"]
mod owned {
impl OwnedRunInputsRecordV1 {
    pub fn validate_admission(&self, event: &JournalEvent) -> Result<(), JournalError> {
        self.data.validate_integrity()?;
        match event {
            JournalEvent::RunAdmissionBudget {
                run,
                artifact_digest,
                input_digest: RunInputBinding::Digest(digest),
                policy_pin: crate::RunPolicyPin::Pinned(_),
                ..
            } if crate::inputs::admission_binding::matches_record(
                self.run().get(),
                run.get(),
                *artifact_digest == self.artifact_digest(),
                *digest == self.input_digest(),
            ) =>
            {
                Ok(())
            }
            _ => Err(OwnedInputError::AdmissionMismatch.into()),
        }
    }
}
}
