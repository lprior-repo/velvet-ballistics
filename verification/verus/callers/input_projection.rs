const CALLS: [&str; 4] = ["input_projection::projection", "input_projection::bundle_status", "input_projection::intact", "input_projection::owner_matches"];
#[path = "crates/vb_storage/src/inputs/owned/record.rs"]
mod record {
impl OwnedRunInputsRecordV1 {
    pub fn restore(&self, workflow: &CompiledWorkflow) -> Result<OwnedRootBundle, JournalError> {
        self.data.validate_integrity()?;
        let body = &self.data.body;
        if !crate::input_projection::projection(
            body.workflow == workflow.digest(),
            body.slots == workflow.slot_count(),
            body.inputs.as_ref() == workflow.input_slots(),
            body.resources == workflow.resource_contract(),
        ) {
            return Err(OwnedInputError::ProjectionMismatch.into());
        }
        let bundle = OwnedRootBundle::new(body.roots.clone(), body.checkpoint.clone(), workflow)
            .map_err(OwnedInputError::Bundle)?;
        use crate::input_projection::Bundle;
        match crate::input_projection::bundle_status(
            bundle.matches_workflow(workflow),
            bundle.roots() == body.roots.as_ref(),
            bundle.checkpoint() == &body.checkpoint,
        ) {
            Bundle::Matched => Ok(bundle),
            Bundle::ProjectionMismatch => Err(OwnedInputError::ProjectionMismatch.into()),
            Bundle::NonCanonical => Err(OwnedInputError::NonCanonicalRoots.into()),
        }
    }
}
}
#[path = "crates/vb_storage/src/inputs/owned/wire.rs"]
mod wire {
impl Wire {
    pub(super) fn validate_integrity(&self) -> Result<(), JournalError> {
        if self.body.version != VERSION {
            return Err(OwnedInputError::UnsupportedVersion {
                version: self.body.version,
            }
            .into());
        }
        if !crate::input_projection::intact(
            self.body.version == VERSION,
            self.body.digest()? == self.digest,
        ) {
            return Err(OwnedInputError::DigestMismatch.into());
        }
        Ok(())
    }
}
impl EnforceKindParity for Wire {
    fn enforce_kind_parity(envelope: &RecordEnvelope, value: &Self) -> Result<(), JournalError> {
        if !crate::input_projection::owner_matches(envelope.sequence, value.body.run.get()) {
            return Err(OwnedInputError::IdentityMismatch.into());
        }
        value.validate_integrity()
    }
}
}
#[path = "crates/vb_storage/src/inputs/mod.rs"]
mod inputs {
impl RunInputsRecord {
    pub fn validate_workflow(&self, workflow: &CompiledWorkflow) -> Result<(), JournalError> {
        let identity = self.workflow_digest == workflow.digest();
        let digest = identity && compute_input_digest(&self.inputs)? == self.input_digest;
        if !crate::input_projection::intact(identity, digest) {
            return Err(JournalError::PayloadDigestMismatch);
        }
        validation::validate_inputs(workflow, &self.inputs)
    }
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
}
