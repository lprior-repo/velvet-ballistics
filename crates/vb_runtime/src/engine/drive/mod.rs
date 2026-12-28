#![forbid(unsafe_code)]

pub(crate) mod actions;
mod list_work;
mod evidence_route;
mod loop_guards;
mod loop_rearm;
pub(crate) mod loop_step;
pub(crate) mod recovery;
pub(crate) mod timers;
pub(crate) mod transitions;

pub use loop_step::{drive_deterministic_full, drive_with_actions};

#[cfg(test)]
#[doc(hidden)]
pub(crate) use actions::{compute_max_parallel_in_flight, emit_slot_evidence};
#[doc(hidden)]
pub(crate) use recovery::DriveState;

#[cfg(test)]
mod tests;
