#![forbid(unsafe_code)]

#[path = "lifecycle/execution_binding.rs"]
mod execution_binding;
#[path = "lifecycle/owned_activation.rs"]
pub(crate) mod owned_activation;
#[path = "lifecycle/recovered_admission.rs"]
mod recovered_admission;
#[path = "lifecycle/recovery_store.rs"]
mod recovery_store;
#[path = "lifecycle/registered_completion.rs"]
mod registered_completion;
#[path = "lifecycle/registered_completion_context.rs"]
mod registered_completion_context;
#[path = "lifecycle/registered_context_helpers.rs"]
mod registered_context_helpers;
mod terminal;
pub(crate) use registered_completion::RegisteredActionContext;

include!("lifecycle/chunk_003.rs");
include!("lifecycle/retry_delay_checkpoint.rs");
include!("lifecycle/retry_delay.rs");
include!("lifecycle/retry_delay_recovery.rs");
include!("lifecycle/chunk_001.rs");
include!("lifecycle/chunk_001/submit.rs");
include!("lifecycle/chunk_001/admission.rs");
include!("lifecycle/chunk_001/resume.rs");
include!("lifecycle/chunk_001/recover.rs");
include!("lifecycle/chunk_001/recover_artifact.rs");
include!("lifecycle/chunk_001/recover_quota.rs");
include!("lifecycle/chunk_001/recover_forget.rs");
include!("lifecycle/chunk_001/open_wait_restore.rs");
include!("lifecycle/chunk_001/resume_helpers.rs");
include!("lifecycle/chunk_001/completion.rs");
include!("lifecycle/chunk_001/ticket.rs");
include!("lifecycle/chunk_002.rs");
include!("lifecycle/chunk_002_run_control.rs");
include!("lifecycle/timer_resolution.rs");
include!("lifecycle/chunk_006.rs");
include!("lifecycle/chunk_005_prepare.rs");
include!("lifecycle/chunk_005_drive_apply.rs");
include!("lifecycle/chunk_005_drive_apply/drive_budgets.rs");
include!("lifecycle/chunk_005_drive_apply/drive_budgets_lifetime.rs");
include!("lifecycle/chunk_005_drive_apply/drive_budgets_counts.rs");
include!("lifecycle/chunk_005_drive_apply/journal_bytes.rs");
include!("lifecycle/chunk_005.rs");
include!("lifecycle/chunk_004.rs");
include!("lifecycle/gate_submission.rs");
include!("lifecycle/gate_registry.rs");
include!("lifecycle/gate_submission_bound.rs");
include!("lifecycle/gate_recovery.rs");
include!("lifecycle/gate_restore.rs");

#[cfg(test)]
pub(crate) mod tests {
    mod recover_command_model {
        use super::*;
        include!("lifecycle_tests/recover_command_model.rs");
    }
    mod registered_model {
        include!("lifecycle_tests/registered_model.rs");
    }
    mod control_inventory {
        include!("lifecycle_tests/control_inventory.rs");
    }

    include!("lifecycle_tests/chunk_001.rs");
    include!("lifecycle_tests/chunk_002.rs");
    include!("lifecycle_tests/chunk_003.rs");
    include!("lifecycle_tests/chunk_004.rs");
    include!("lifecycle_tests/submission_pair_tests.rs");
    include!("lifecycle_tests/atomic_preflight_regressions.rs");
    include!("lifecycle_tests/atomic_issuance_activation.rs");
    include!("lifecycle_tests/chunk_005.rs");
    include!("lifecycle_tests/chunk_006.rs");
    include!("lifecycle_tests/chunk_007.rs");
    include!("lifecycle_tests/chunk_008.rs");
    include!("lifecycle_tests/chunk_009.rs");
    include!("lifecycle_tests/chunk_010.rs");
    include!("lifecycle_tests/chunk_011.rs");
    include!("lifecycle_tests/chunk_012.rs");
    include!("lifecycle_tests/recovery_context_tests.rs");
    include!("lifecycle_tests/contract_validation_tests.rs");
    include!("lifecycle_tests/action_recovery_tests.rs");
    include!("lifecycle_tests/gate_restore_atomic.rs");
    mod recovery_sequence {
        include!("lifecycle_tests/recovery_sequence.rs");
    }
    include!("lifecycle_tests/secret_recovery_tests.rs");
    include!("lifecycle_tests/lifetime_clock_regressions.rs");
    include!("lifecycle_tests/fix_e_terminal_commit.rs");
    include!("lifecycle_tests/legacy_completion_budget_ticket_tests.rs");
    include!("lifecycle_tests/completion_budget_ticket_tests.rs");
    include!("lifecycle_tests/issued_action_tests.rs");
    include!("lifecycle_tests/cancel_kill_refusal_tests.rs");
    #[cfg(not(kani))]
    mod terminal_commit_model {
        include!("lifecycle_tests/terminal_commit_model.rs");
    }
    #[cfg(not(kani))]
    mod drive_commit_model {
        include!("lifecycle_tests/drive_commit_model.rs");
    }
    #[cfg(not(kani))]
    mod handler_entry_model {
        include!("lifecycle_tests/handler_entry_model.rs");
    }
    #[cfg(not(kani))]
    mod ended_runs_model {
        include!("lifecycle_tests/ended_runs_model.rs");
    }
    #[cfg(not(kani))]
    mod journal_cursor_model {
        include!("lifecycle_tests/journal_cursor_model.rs");
    }
    #[cfg(not(kani))]
    mod terminal_model {
        include!("lifecycle_tests/terminal_model.rs");
    }
    #[cfg(not(kani))]
    mod terminal_restart_model {
        include!("lifecycle_tests/terminal_restart_model.rs");
    }
    #[cfg(not(kani))]
    mod delivery_model {
        include!("lifecycle_tests/delivery_model.rs");
    }
    #[cfg(not(kani))]
    mod dropped_delivery_tests {
        include!("lifecycle_tests/dropped_delivery_tests.rs");
    }
    #[cfg(not(kani))]
    mod resume_model {
        include!("lifecycle_tests/resume_model.rs");
    }
    #[cfg(not(kani))]
    mod timer_generation_model {
        use super::*;
        include!("lifecycle_tests/timer_generation_model.rs");
    }
    include!("lifecycle_tests/timer_due_regressions.rs");
    include!("lifecycle_tests/timer_retry_regressions.rs");
    include!("lifecycle_tests/timer_answer_regressions.rs");
    include!("lifecycle_tests/resume_while_suspended_regressions.rs");
    include!("lifecycle_tests/timer_cold_regressions.rs");
    include!("lifecycle_tests/wait_deadline_replay.rs");
    include!("lifecycle_tests/timer_wheel_authority_regressions.rs");
    include!("lifecycle_tests/timer_wheel_capacity_regressions.rs");
    include!("lifecycle_tests/timer_wheel_integration_regressions.rs");
    include!("lifecycle_tests/timer_cold_continuation_regressions.rs");
    include!("lifecycle_tests/timer_pending_work_regressions.rs");
    include!("lifecycle_tests/timer_preparation_refusal_regressions.rs");
    include!("lifecycle_tests/timer_registration_refusal_regressions.rs");
    include!("lifecycle_tests/chunk_013.rs");
    include!("lifecycle_tests/chunk_014.rs");
    include!("lifecycle_tests/stale_run_attempt_tests.rs");
    include!("lifecycle_tests/unstartable_step_tests.rs");

    mod strict_policy_sequence {
        include!("lifecycle_tests/strict_policy_sequence.rs");
    }

    mod strict_gate_sequence {
        include!("lifecycle_tests/strict_gate_sequence.rs");
    }

    mod strict_gate_opened_sequence {
        include!("lifecycle_tests/strict_gate_opened_sequence.rs");
    }

    mod gate_submission {
        include!("lifecycle_tests/gate_submission.rs");
        include!("lifecycle_tests/gate_submission_atomic_failure.rs");
    }

    mod gate_bound_submission {
        include!("lifecycle_tests/gate_bound_submission.rs");
    }

    mod tick_row_budget {
        include!("lifecycle_tests/tick_row_budget.rs");
    }
}

/// A drive that ends at this step without evidence rows, and what its caller does
/// when the journal refuses.
#[cfg(all(test, not(kani)))]
impl Shard {
    pub(in crate::shard) fn await_timer(
        &mut self,
        run: RunId,
        state: RunState,
        kind: PendingTimerKind,
    ) -> RuntimeResult<()> {
        let before = state.clone();
        let applied = self.commit_awaiting_timer(run, state, kind, &mut EvidenceCollector::new());
        self.after_drive(run, before, applied)
    }

    pub(in crate::shard) fn await_action(
        &mut self,
        run: RunId,
        state: RunState,
        ticket: ActionTicket,
    ) -> RuntimeResult<()> {
        let before = state.clone();
        let applied =
            self.commit_awaiting_action(run, state, ticket, &mut EvidenceCollector::new());
        self.after_drive(run, before, applied)
    }

    fn after_drive(
        &mut self,
        run: RunId,
        before: RunState,
        applied: Result<(), DriveApplyFailure>,
    ) -> RuntimeResult<()> {
        match applied {
            Ok(()) => Ok(()),
            Err(DriveApplyFailure::BeforeCommit(error)) => {
                self.restore_run_state_after_drive_failure(run, before, error)
            }
            Err(DriveApplyFailure::AfterCommit(error)) => Err(error),
        }
    }
}
