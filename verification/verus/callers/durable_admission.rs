const CALLS: [&str; 1] = ["durable_admission::agrees"];

#[path = "crates/vb_runtime/src/runtime/retry_recovery/validation.rs"]
mod validation {
    fn validate_admission_matches_rows(
        admission: &crate::admission::RunAdmission,
        facts: &CheckpointFacts<'_>,
    ) -> RuntimeResult<()> {
        let recorded = facts.run.admission;
        if !durable_admission::agrees(durable_admission::Agreement {
            artifact: admission.artifact_digest() == recorded.artifact_digest(),
            policy: admission.policy() == recorded.policy(),
            pin: admission.policy_pin() == recorded.policy_pin(),
            budget: admission.budget() == recorded.budget(),
            grants: admission.granted_capabilities() == recorded.granted_capabilities(),
            tenant: admission.tenant() == facts.tenant,
        }) {
            return Err(invalid(
                "checkpoint admission differs from durable admission",
            ));
        }
        Ok(())
    }
}
