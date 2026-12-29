const CALLS: [&str; 2] = ["evidence::current", "evidence::policy"];

#[path = "crates/vb_runtime/src/recovery/full/admission.rs"]
mod admission {
pub(crate) fn validate_recovered_admission_evidence(
    evidence: RecoveredAdmissionEvidence<'_>,
) -> RuntimeResult<()> {
    validate_current_admission(evidence.admission)?;
    let binding = crate::ipc_refinement::strict_admission_refinement(
        evidence.admission,
        evidence.artifact.digest,
        evidence.context.run,
        evidence.context.runtime_policy,
    );
    identity::validate(
        binding.run_id_matches,
        binding.policy_matches,
        binding.artifact_digest_matches,
        evidence.artifact.source_digest == evidence.context.expected_workflow,
        evidence.workflow.digest() == evidence.context.expected_workflow,
    )
    .map_err(admission_identity_error)?;
    validate_recovered_policy_digest(evidence.artifact, evidence.workflow)?;
    validate_recovered_policy_pin(evidence.admission, evidence.artifact)?;
    validate_recovered_capabilities(evidence.admission.granted_capabilities(), evidence.artifact)?;
    validate_recovered_budget(evidence.admission, evidence.workflow)
}

fn admission_identity_error(mismatch: identity::Mismatch) -> RuntimeError {
    cannot_resume_error(match mismatch {
        identity::Mismatch::Run => "admission_run_mismatch",
        identity::Mismatch::Policy => "admission_policy_mismatch",
        identity::Mismatch::Artifact => "artifact_digest_mismatch",
        identity::Mismatch::Workflow => "workflow_digest_mismatch",
    })
}

pub(crate) fn validate_current_admission(
    admission: &crate::admission::RunAdmission,
) -> RuntimeResult<()> {
    evidence::current(
        admission.budget().is_some(),
        matches!(
            admission.input_digest(),
            vb_storage::RunInputBinding::Digest(_)
        ),
        matches!(admission.policy_pin(), vb_storage::RunPolicyPin::Pinned(_)),
    )
    .map_err(|missing| {
        cannot_resume_error(match missing {
            evidence::Missing::Budget => "admission_budget_missing",
            evidence::Missing::Input => "admission_input_binding_missing",
            evidence::Missing::Policy => "admission_policy_pin_missing",
        })
    })
}

fn validate_recovered_policy_digest(
    artifact: &vb_storage::admission::AcceptedArtifact,
    workflow: &CompiledWorkflow,
) -> RuntimeResult<()> {
    let comparison = vb_storage::admission::compute_policy_digest(workflow)
        .ok()
        .map(|expected| artifact.policy_digest == expected);
    evidence::policy(comparison).map_err(|_| cannot_resume_error("admission_policy_mismatch"))
}

pub(crate) fn validate_recovered_policy_pin(
    admission: &crate::admission::RunAdmission,
    artifact: &vb_storage::admission::AcceptedArtifact,
) -> RuntimeResult<()> {
    let comparison = match admission.policy_pin() {
        vb_storage::RunPolicyPin::Unverified => None,
        vb_storage::RunPolicyPin::Pinned(pin) => Some(pin == artifact.policy_digest),
    };
    evidence::policy(comparison).map_err(|error| {
        cannot_resume_error(match error {
            evidence::PolicyError::Missing => "admission_policy_pin_missing",
            evidence::PolicyError::Mismatch => "admission_policy_pin_mismatch",
        })
    })
}

}
