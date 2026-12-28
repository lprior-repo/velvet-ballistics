const CALLS: [&str; 2] = ["submission_policy::exact_grants", "submission_policy::requirement"];
#[path = "crates/vb_storage/src/inputs/submission.rs"]
mod submission {
impl RunSubmission {
    fn validate_policy(&self, policy: RuntimePolicy) -> Result<(), JournalError> {
        self.validate_policy_requirements(policy)?;
        if !crate::submission_policy::exact_grants(self.artifact.required_capabilities.len(), 0) {
            return Err(JournalError::CapabilityDenied);
        }
        crate::admission::verify_accepted_artifact_for_policy(&self.artifact, policy)?;
        Ok(())
    }
    fn validate_policy_requirements(&self, policy: RuntimePolicy) -> Result<(), JournalError> {
        use crate::submission_policy::Requirement;
        let known = matches!(
            policy,
            RuntimePolicy::Relaxed | RuntimePolicy::Journaled | RuntimePolicy::Strict
        );
        match crate::submission_policy::requirement(known, policy == RuntimePolicy::Relaxed) {
            Requirement::Refuse => return Err(JournalError::AdmissionRequired),
            Requirement::Relaxed => return Ok(()),
            Requirement::CheckLive => {
                let decision = self.ir_compat_decision();
                if decision.authorize_live_effect().is_err() {
                    return Err(JournalError::ArtifactVersionIncompatible {
                        held: self.artifact.artifact_version,
                        required: crate::compat::CURRENT_IR_VERSION,
                        class: decision.class,
                    });
                }
            }
        }
        Ok(())
    }
}
}
#[path = "crates/vb_storage/src/inputs/submission/catalog.rs"]
mod catalog {
fn validate_capability_grants(
    required: &[Capability],
    granted: &CapabilitySet,
) -> Result<(), JournalError> {
    let mut unique_required: usize = 0;
    for (idx, capability) in required.iter().enumerate() {
        if !granted.grants(capability) {
            return Err(JournalError::CapabilityDenied);
        }
        let seen_before = required
            .get(..idx)
            .is_some_and(|prefix| prefix.iter().any(|prev| prev == capability));
        if !seen_before {
            unique_required = unique_required
                .checked_add(1)
                .ok_or(JournalError::CapabilityDenied)?;
        }
    }
    if !crate::submission_policy::exact_grants(unique_required, granted.len()) {
        return Err(JournalError::CapabilityDenied);
    }
    Ok(())
}
}
#[path = "crates/vb_storage/src/inputs/submission.rs"]
mod endpoint_stage {
impl RunSubmission {
    fn stage(&self, batch: &mut crate::JournalWriteBatch<'_>) -> Result<(), JournalError> {
        batch.put_workflow_source(&self.source)?;
        let ir =
            postcard::to_allocvec(&self.artifact).map_err(JournalError::PostcardEncodeFailed)?;
        batch.put_compiled_ir(&CompiledIrRecord {
            digest: self.artifact.digest,
            ir,
        })?;
        self.inputs.stage(batch)?;
        batch.put_run_header(&self.header)?;
        batch.put_workflow_index(self.header.workflow_id, self.header.run)?;
        batch.put_status_index(
            crate::IndexStatusState::Submitted,
            self.header.accepted_at_ms,
            self.header.run,
        )
    }
}
}
#[path = "crates/vb_storage/src/inputs/submission.rs"]
mod endpoint_admission_event {
impl RunSubmission {
    fn admission_event(&self, policy: RuntimePolicy) -> JournalEvent {
        match self.budget {
            Some(budget) => JournalEvent::RunAdmissionBudget {
                run: self.header.run,
                seq: EventSeq::new(1),
                artifact_digest: self.artifact.digest,
                input_digest: crate::RunInputBinding::Digest(self.inputs.input_digest()),
                policy_pin: crate::RunPolicyPin::Pinned(self.artifact.policy_digest),
                granted_capabilities: self.granted_capabilities.clone(),
                policy,
                budget,
            },
            None => JournalEvent::RunAdmission {
                input_digest: crate::RunInputBinding::Digest(self.inputs.input_digest()),
                run: self.header.run,
                seq: EventSeq::new(1),
                artifact_digest: self.artifact.digest,
                policy_pin: crate::RunPolicyPin::Pinned(self.artifact.policy_digest),
                granted_capabilities: self.granted_capabilities.clone(),
                policy,
            },
        }
    }
}
}
#[path = "crates/vb_storage/src/inputs/submission/catalog.rs"]
mod endpoint_artifact_policy {
fn artifact_policy(artifact: &crate::AcceptedArtifact) -> RuntimePolicy {
    match &artifact.verification.evidence {
        vb_core::artifact::ArtifactEvidence::Packed(packed) => packed.base.admission_policy,
        vb_core::artifact::ArtifactEvidence::Verified(evidence) => evidence.admission_policy,
        vb_core::artifact::ArtifactEvidence::Unverified => RuntimePolicy::Strict,
    }
}
}
