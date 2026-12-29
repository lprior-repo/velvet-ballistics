#![forbid(unsafe_code)]

pub mod complete_scalar;
pub mod hydrate;
pub mod hydrate_support;
pub mod recover;
pub mod replay;
mod run_attempt_kernel;
pub mod types;

#[cfg(kani)]
#[path = "../verification/kani/recovery_kani.rs"]
pub mod kani;

#[cfg(flux)]
pub mod flux_replay;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod vb_h6ix_tests;

#[cfg(test)]
mod recovery_unit_tests;

pub use types::{
    ActionAbiDigestComparison, ActionReplayTracker, DigestCheck, DigestPair,
    DigestVerificationRequest, FullDigestEvidence, MissingRunStateComponent,
    MissingRunStateComponents, NonResumableRecoveryFrameSeedProduct, PolicyDigestComparison,
    RecoveredPendingAction, RecoveredRunAdmission, RecoveredSlotEntry, RecoveredStepEntry,
    RecoveredStepState, RecoveryCannotResumeState, RecoveryError, RecoveryFrameSeed,
    RecoveryFrameSeedProduct, RecoveryHydration, RecoveryResult, RecoveryRuntimeSummary,
    RecoveryTerminalState, ResumableRecoveryFrameSeedProduct, RunSnapshot,
    UnsupportedRecoveryState,
};

pub use replay::{
    OwnedForEachReplay, OwnedForEachReplayWithCollectSnapshots, PendingActionRows,
    RecoveryFrameSeedBuilder, ReplayedRowCounts, StepOrder, action_abi_digests, extract_terminal,
    is_owned_for_each_contract, is_owned_input_replay_contract, is_terminal_event, load_run_plan,
    load_snapshot, recover_full_journal, recover_raw_runtime_frame_seed_from_events,
    recover_raw_runtime_frame_seed_from_events_with_workflow, recover_run_for_plan,
    recover_runtime_frame_seed_from_events, recover_runtime_frame_seed_from_events_with_workflow,
    recover_snapshot_plus_tail, replay_between_steps, replay_events, replay_events_for_plan,
    replay_owned_for_each, replay_owned_for_each_with_collect_snapshots, replay_retried_run,
    replayed_seed, summarize_recovery_events, summarize_replayed_events,
};

pub use hydrate::{hydrate_run_frame, hydrate_run_frame_from_events};
pub use recover::{
    check_action_abi_digest, check_action_abi_digests, check_compiled_ir_digest,
    check_policy_digest, check_policy_digests, check_workflow_source_digest,
    recover_all_incomplete_runs, recover_raw_runtime_frame_seed, recover_runtime_frame_seed,
    recover_runtime_summary, recover_runtime_summary_with_expected, verify_digests,
};
pub use replay::attempt::{current_attempt_events, run_attempt};
