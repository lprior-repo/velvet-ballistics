#[cfg(test)]
pub(crate) mod proptest;

#[cfg(all(flux, feature = "vb-y9d3v-flux-refinements"))]
pub(crate) mod flux {
    pub(crate) mod vb_y9d3v_action_ticket_refinements;
}

#[cfg(verus)]
pub mod verus {
    pub mod vb_y9d3v_action_fence;
}

#[cfg(kani)]
pub(crate) mod kani {
    pub(crate) mod kani_admission_ordering;
    #[cfg(feature = "vb-y9d3v-attempt-fence")]
    pub(crate) mod kani_attempt_fence_harnesses;
    pub(crate) mod kani_engine_signals;
    // Distinct module names keep Kani substring filters from selecting siblings.
    #[path = "kani_for_each_ordering.rs"]
    pub(crate) mod for_each_checks;
    pub(crate) mod kani_recovery_hydration;
    #[cfg(feature = "kani-vb-4969v-runtime-a3")]
    pub(crate) mod kani_resume_state_machine;
    pub(crate) mod kani_retry_math;
    #[cfg(feature = "kani-sxkz6-shard-for-run")]
    pub(crate) mod kani_sxkz6_shard_for_run;
    pub(crate) mod kani_terminal_state;
    #[path = "kani_together_ordering.rs"]
    pub(crate) mod together_checks;
    #[cfg(feature = "kani-vb-4969v-aggregate-invariant")]
    pub(crate) mod kani_vb4969v_aggregate_invariant;
}
