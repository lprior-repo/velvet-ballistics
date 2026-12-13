#![forbid(unsafe_code)]

use std::time::Instant;
use vb_core::action::ActionTicket;
use vb_core::ids::{RunId, SlotIdx};

use crate::journal::RuntimeJournalEvent;
use crate::trace::TraceEvent;
use crate::{RuntimeError, RuntimeResult};

use crate::shard::types::{
    PendingTimer, PendingTimerKind, RunState, RuntimeEvent, RuntimeState, Shard,
};

include!("transitions/timer_registration.rs");

#[derive(Debug)]
pub(crate) enum TransitionOutcome {
    Applied,
    JournalBudgetExceeded(Box<RunState>),
}

impl TransitionOutcome {
    #[cold]
    fn journal_budget_exceeded(state: RunState) -> Self {
        Self::JournalBudgetExceeded(Box::new(state))
    }
}

include!("transitions/timer_methods.rs");

impl Shard {
    pub(crate) fn apply(&mut self, run: RunId, event: RuntimeEvent) -> RuntimeResult<()> {
        match event {
            RuntimeEvent::Submit => {
                self.runtime_state_insert(run, RuntimeState::Initial)?;
            }
            RuntimeEvent::Resume => {
                self.runtime_state_insert(run, RuntimeState::Resuming)?;
            }
            RuntimeEvent::ResumeRollback => {
                self.runtime_state_insert(run, RuntimeState::Resumable)?;
            }
            RuntimeEvent::DriveContinue => {
                self.runtime_state_insert(run, RuntimeState::Running)?;
            }
            RuntimeEvent::AwaitAction | RuntimeEvent::AwaitTimer => {
                self.runtime_state_insert(run, RuntimeState::Resumable)?;
            }
            RuntimeEvent::Fail | RuntimeEvent::TerminalRemove | RuntimeEvent::DriveFinished => {
                self.runtime_state_terminal_clear(run);
            }
        }
        Ok(())
    }

    pub(crate) fn keep_run(&mut self, run: RunId, state: RunState) -> RuntimeResult<()> {
        self.add_executed_step_delta(run, state.frame.executed());
        self.run_state_insert(run, state)?;
        Ok(())
    }

    pub(crate) fn finish_run(
        &mut self,
        run: RunId,
        mut state: RunState,
    ) -> RuntimeResult<TransitionOutcome> {
        let result = match crate::shard::helpers::result_slot_for_finished_run(&state) {
            Some(slot) => slot,
            None => SlotIdx::ZERO,
        };
        let event = RuntimeJournalEvent::RunFinished {
            run,
            result,
            attempt: state.run_attempt.get(),
        };
        let projected = self.journal_bytes_after_append(&state, core::slice::from_ref(&event))?;
        if Self::journal_bytes_exceeds_budget(&state, projected) {
            return Ok(TransitionOutcome::journal_budget_exceeded(state));
        }
        if let Err(error) = self.append_journal_event(event) {
            return self
                .rollback_run_state_preserving_error("finish_run", run, state, error)
                .map(|()| TransitionOutcome::Applied);
        }
        state.journal_bytes_written = projected;
        self.finish_run_after_journaled(run, state)?;
        Ok(TransitionOutcome::Applied)
    }

    pub(crate) fn await_action(
        &mut self,
        run: RunId,
        state: RunState,
        ticket: ActionTicket,
    ) -> RuntimeResult<TransitionOutcome> {
        let step = state.frame.pc();
        let ticket = normalize_action_ticket(&state, ticket)?;
        let output = crate::shard::helpers::action_output_slot(&state, ticket.step)?;
        let input = crate::shard::helpers::action_input_slot(&state, ticket.step)?;
        let action_abi_digest = self.action_abi_digest_for_run_action(run, ticket.action)?;
        let event = RuntimeJournalEvent::ActionScheduledTicket {
            ticket,
            input,
            output,
            action_abi_digest,
        };
        self.apply_action_schedule(run, state, ticket, step, event)
    }
    fn apply_action_schedule(
        &mut self,
        run: RunId,
        mut state: RunState,
        ticket: ActionTicket,
        step: vb_core::ids::StepIdx,
        event: RuntimeJournalEvent,
    ) -> RuntimeResult<TransitionOutcome> {
        let projected = self.journal_bytes_after_append(&state, core::slice::from_ref(&event))?;
        if Self::journal_bytes_exceeds_budget(&state, projected) {
            return Ok(TransitionOutcome::journal_budget_exceeded(state));
        }
        if let Err(error) = self.append_journal_event(event) {
            self.run_state_insert(run, state)?;
            return Err(error);
        }
        state.journal_bytes_written = projected;
        crate::shard::helpers::record_scheduled_attempt(&mut state, ticket);
        self.fencing_tokens.restore(run, ticket.fencing_token);
        self.add_executed_step_delta(run, state.frame.executed());
        self.trace_ring
            .push(TraceEvent::ActionScheduled { run, step });
        if let Err(error) = self.pending_action_insert(run, ticket) {
            self.run_state_insert(run, state)?;
            return Err(error);
        }
        self.run_state_insert(run, state)?;
        Ok(TransitionOutcome::Applied)
    }

    pub(crate) fn fail_run_state(
        &mut self,
        run: RunId,
        mut state: RunState,
    ) -> RuntimeResult<TransitionOutcome> {
        let event = RuntimeJournalEvent::RunFailed {
            run,
            attempt: state.run_attempt.get(),
        };
        let projected = self.journal_bytes_after_append(&state, core::slice::from_ref(&event))?;
        if Self::journal_bytes_exceeds_budget(&state, projected) {
            return Ok(TransitionOutcome::journal_budget_exceeded(state));
        }
        if let Err(error) = self.append_journal_event(event) {
            return self
                .rollback_run_state_preserving_error("fail_run_state", run, state, error)
                .map(|()| TransitionOutcome::Applied);
        }
        state.journal_bytes_written = projected;
        let retry_step = state.frame.pc();
        self.fail_run_state_with_retry_checkpoint(run, retry_step, state)?;
        Ok(TransitionOutcome::Applied)
    }
}
fn normalize_action_ticket(state: &RunState, ticket: ActionTicket) -> RuntimeResult<ActionTicket> {
    let capacity = match crate::shard::helpers::retry_policy_after_action(state, ticket.step) {
        Ok(policy) => policy.max_attempts,
        Err(RuntimeError::UnsupportedOperation {
            operation: "retry_metadata_missing",
        }) => ticket.capacity,
        Err(error) => return Err(error),
    };
    crate::shard::helpers::normalize_scheduled_ticket(state, ActionTicket { capacity, ..ticket })
}
