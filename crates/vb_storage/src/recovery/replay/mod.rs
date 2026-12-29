#![forbid(unsafe_code)]

pub mod attempt;
mod attempt_kernel;
pub mod core;
mod fallback;
pub mod owned_for_each;
mod owned_for_each_summary;
#[cfg(test)]
mod recovery_replay_model;
pub mod summary;

pub use core::{
    StepOrder, action_abi_digests, extract_terminal, is_terminal_event, load_run_plan,
    load_snapshot, recover_full_journal, recover_run_for_plan, recover_snapshot_plus_tail,
    replay_events, replay_events_for_plan,
};
pub use owned_for_each::{
    OwnedForEachReplay, OwnedForEachReplayWithCollectSnapshots, is_owned_for_each_contract,
    is_owned_input_replay_contract, replay_between_steps, replay_owned_for_each,
    replay_owned_for_each_with_collect_snapshots, replay_retried_run, replayed_seed,
};
pub use owned_for_each_summary::{PendingActionRows, ReplayedRowCounts, summarize_replayed_events};
pub use summary::{
    RecoveryFrameSeedBuilder, apply_summary_event, recover_raw_runtime_frame_seed_from_events,
    recover_raw_runtime_frame_seed_from_events_with_workflow, recover_run_admission_from_events,
    recover_runtime_frame_seed_from_events, recover_runtime_frame_seed_from_events_with_workflow,
    summarize_recovery_events,
};
