//   - `ActionReplayTracker`                          <- crates/vb_storage/src/recovery/types/replay.rs:17-23
//   - `ActionReplayTracker::new`                     <- crates/vb_storage/src/recovery/types/replay.rs:51-59
//   - `ActionReplayTracker::mark_completed`          <- crates/vb_storage/src/recovery/types/replay.rs:131-133
//   - `ActionReplayTracker::mark_failed`              <- crates/vb_storage/src/recovery/types/replay.rs:224-226
//   - `ActionReplayTracker::has_completed`           <- crates/vb_storage/src/recovery/types/replay.rs:229-231
//   - `ActionReplayTracker::has_failed`              <- crates/vb_storage/src/recovery/types/replay.rs:234-236
//   - `ActionReplayTracker::is_resolved`             <- crates/vb_storage/src/recovery/types/replay.rs:239-241
//   - `ActionReplayTracker::default`                 <- crates/vb_storage/src/recovery/types/replay.rs:244-248
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[verifier::external]
#[path = "production_inner/action_replay_tracker_production.rs"]
pub mod prod_src;

pub use prod_src::ActionReplayTracker;

} // verus!
