#![forbid(unsafe_code)]

pub(crate) mod admission;
pub mod core;
pub(crate) use self::admission::{verify_compiled_ir_record_digest, verify_content_digest};
pub(crate) mod append;
mod append_baseline;
mod append_place;
pub(crate) mod artifact_acceptance;
pub(crate) mod artifact_index;
pub(crate) mod batch;
mod emergency_deny;
pub use self::emergency_deny::EmergencyDenyState;
pub(crate) use self::emergency_deny::{EMERGENCY_DENY_ACTIVE_MARKER, EMERGENCY_DENY_KEY};
pub mod checkpoints;
pub mod incident;
#[cfg(any(test, feature = "test-util"))]
pub(crate) mod injection;
pub(crate) mod internal;
pub mod parse;
pub mod readonly;
pub(crate) mod replay;
pub(crate) mod source;
pub mod startup_discovery;

#[cfg(test)]
mod append_place_tests;
#[cfg(test)]
mod checkpoints_tests;
#[cfg(test)]
mod emergency_deny_tests;
#[cfg(test)]
mod journal_event_tests;
#[cfg(test)]
mod regression_tests_vb_1rqz7;
#[cfg(test)]
mod regression_tests_vb_xsu4g;
#[cfg(test)]
mod tests;

pub use self::core::{EventReplayLimit, FjallJournal};
pub use self::parse::parse_event;
pub use self::readonly::ReadOnlyJournal;

#[cfg(test)]
pub(crate) mod write_fence;
