#![forbid(unsafe_code)]

pub(crate) mod checkpoint_due;

mod ask_authority;
mod await_deadline;
#[cfg(test)]
mod await_deadline_boundary;
mod awaiting_kernel;
pub(crate) mod boundary_kernel;
pub mod completion_watermark;
pub mod contract_validation;
mod delivery;
pub(crate) use delivery::CancelRequest;
pub mod directive;
mod failure_kernel;
mod fencing;
mod fencing_kernel;
mod fixed_timers;
pub(crate) mod generation_floor;
pub(crate) mod generation_range;
mod handle_missing_budget_kernel;
mod has_live_suspension_kernel;
pub mod helpers;
pub(crate) mod history_room;
pub mod impl_;
mod issued;
pub(crate) mod journal_ledger;
pub mod lifecycle;
mod open_gate_for_kernel;
pub(crate) mod queue_depth;
mod resume_decision;
mod validate_run_exists_kernel;
#[cfg(kani)]
pub(crate) use resume_decision::{ResumeDecision, resume_decision};
pub(crate) mod run_failure;
pub(crate) mod run_limits;
pub(crate) mod run_table;
mod secrets;
pub mod snapshot;
#[cfg(any(test, kani))]
pub(crate) mod tests;
pub(crate) mod ticket_kernel;
mod timer_authority;
mod timer_table;
pub mod timer_wheel;
pub mod transitions;
pub mod transitions_cleanup;
pub(crate) mod turn;
pub mod types;
pub mod value_reservation;

pub use completion_watermark::{CompletionDrain, CompletionWatermark, CompletionWatermarkError};
pub use directive::ShardDirective;
pub(crate) use fencing::issued_behind;
pub(crate) use issued::Issued;
pub use run_failure::RetryWithheld;
pub use snapshot::{
    PendingActionBoundarySnapshot, PendingAskBoundarySnapshot, PendingAskTimeoutBoundarySnapshot,
    PendingTimerBoundarySnapshot, ShardPendingBoundarySnapshot,
};
pub use types::{
    AskAnswer, AskTicket, InspectResponse, InspectSnapshot, InspectSnapshotFormatter,
    MAX_COMMAND_QUEUE_CAPACITY, PendingTimer, PendingTimerKind, ResumeError, ResumeResult,
    ResumeStatus, RunState, RuntimeEvent, RuntimeState, Shard, ShardCommand, ShardConfig,
    ShardHealth, ShardStatus, TimerDeadline, TimerDuration, TimerKind, TimerTick,
};

pub use vb_core::ids::RunId;

pub use helpers::{
    advance_after_action_completion, advance_after_timer_fire, find_error_handler_for_failure,
    new_action_attempts, record_retry_attempt, record_scheduled_attempt,
    result_slot_for_finished_run, retry_metadata_exists, retry_policy_after_action,
    seed_input_slots, snapshot_from_state, timer_registration_required, validate_action_completion,
};

/// Whether a journal with `held` rows can fit another drive of `batch` evidence
/// rows and still reserve its ending. Callers supply the effective batch size.
#[must_use]
pub const fn history_fits_drive(held: u64, batch: u64) -> bool {
    history_room::may_serve(
        held,
        batch.saturating_add(history_room::ROWS_AROUND_A_DRIVE),
        history_room::ENDING_ROWS,
        vb_storage::MAX_RUN_EVENTS,
    )
}
