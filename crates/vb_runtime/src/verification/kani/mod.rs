#![cfg(kani)]
#![forbid(unsafe_code)]

pub(crate) mod kani_engine_signals;
// Kani matches --harness by substring. Keep the module names distinct
// from each proof so a single ordering filter never runs its siblings.
#[path = "kani_for_each_ordering.rs"]
pub(crate) mod for_each_checks;
pub(crate) mod kani_retry_math;
#[path = "kani_together_ordering.rs"]
pub(crate) mod together_checks;

#[cfg(feature = "vb-y9d3v-attempt-fence")]
pub(crate) mod kani_attempt_fence_harnesses;
#[cfg(feature = "kani-sxkz6-shard-for-run")]
pub(crate) mod kani_sxkz6_shard_for_run;

pub(crate) mod kani_admission_ordering;
pub(crate) mod kani_ask_answer_lifecycle;
pub(crate) mod kani_resume_state_machine;
