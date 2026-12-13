// `crates/vb_storage/src/recovery/types/replay.rs:17-231`, with retry-authority
// methods from `crates/vb_storage/src/recovery/retry_authority.rs:5-69`.
//   - `ActionReplayTracker`                          <- crates/vb_storage/src/recovery/types/replay.rs:17-23
//   - `ActionReplayTracker::new`                     <- crates/vb_storage/src/recovery/types/replay.rs:51-59
//   - `ActionReplayTracker::mark_completed`          <- crates/vb_storage/src/recovery/types/replay.rs:121-123
//   - `ActionReplayTracker::mark_failed`             <- crates/vb_storage/src/recovery/types/replay.rs:207-209
//   - `ActionReplayTracker::has_completed`           <- crates/vb_storage/src/recovery/types/replay.rs:212-214
//   - `ActionReplayTracker::has_failed`              <- crates/vb_storage/src/recovery/types/replay.rs:217-219
//   - `ActionReplayTracker::is_resolved`             <- crates/vb_storage/src/recovery/types/replay.rs:222-224
//   - `ActionReplayTracker::default`                 <- crates/vb_storage/src/recovery/types/replay.rs:228-230
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[verifier::external]
#[path = "production_inner/action_replay_tracker_production.rs"]
pub mod prod_src;

pub use prod_src::ActionReplayTracker;

}
