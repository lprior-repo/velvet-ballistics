const CALLS: [&str; 2] = ["derived_admission::evidence", "derived_admission::accepts"];

#[path = "crates/vb_runtime/src/runtime/retry_recovery/validation.rs"]
mod validation {
    fn validate_derived_admission(
        admission: &crate::admission::RunAdmission,
        artifact: &vb_storage::AcceptedArtifact,
    ) -> RuntimeResult<()> {
        use vb_core::RuntimePolicy;
        let stage = derived_admission::evidence(
            admission.policy() == RuntimePolicy::Strict,
            admission.policy() == RuntimePolicy::Journaled,
            admission.idempotency_attested() == artifact.verification.idempotency_attested.as_ref(),
        );
        let same_decision = matches!(stage, derived_admission::Evidence::CheckCompatibility)
            && admission.ir_compat_decision()
                == Some(
                    crate::admission::check_artifact_ir_version(artifact)
                        .map_err(|_| invalid("artifact compatibility decision"))?,
                );
        if !derived_admission::accepts(stage, same_decision) {
            return Err(invalid(
                "checkpoint derived admission authority differs from artifact",
            ));
        }
        Ok(())
    }
}
