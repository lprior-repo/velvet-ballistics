#![forbid(unsafe_code)]

use vb_core::action::ActionTicket;
use vb_core::ids::{RunId, SlotIdx};

use crate::journal::RuntimeJournalEvent;
use crate::trace::TraceEvent;
use crate::{RuntimeError, RuntimeResult};

use crate::shard::run_failure::BudgetGate;
use crate::shard::types::{PendingTimer, PendingTimerKind, RunState, RuntimeEvent, Shard};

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

#[cfg(all(test, not(kani)))]
std::thread_local! {
    pub(super) static APPLIED: std::cell::RefCell<Option<Vec<(RunId, RuntimeEvent)>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(all(test, not(kani)))]
fn record_applied(run: RunId, event: RuntimeEvent) {
    APPLIED.with_borrow_mut(|trace| {
        if let Some(events) = trace {
            events.push((run, event));
        }
    });
}

impl Shard {
    pub(crate) fn apply(&mut self, run: RunId, event: RuntimeEvent) -> RuntimeResult<()> {
        match event.target() {
            Some(state) => {
                self.runtime_state_insert(run, state)?;
            }
            None => self.runtime_state_terminal_clear(run),
        }
        #[cfg(all(test, not(kani)))]
        record_applied(run, event);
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
        match self.append_event_within_budget(&state, event) {
            Ok(Some(bytes)) => {
                state.journal_bytes_written = bytes;
                self.finish_run_after_journaled(run, state)?;
                Ok(TransitionOutcome::Applied)
            }
            Ok(None) => Ok(TransitionOutcome::journal_budget_exceeded(state)),
            Err(error) => self
                .rollback_run_state_preserving_error("finish_run", run, state, error)
                .map(|()| TransitionOutcome::Applied),
        }
    }

    /// Returns the charged journal bytes, or `None` when the budget has no room.
    fn append_event_within_budget(
        &mut self,
        state: &RunState,
        event: RuntimeJournalEvent,
    ) -> RuntimeResult<Option<u64>> {
        let bytes = self.journal_bytes_after_append(state, core::slice::from_ref(&event))?;
        if Self::journal_bytes_exceeds_budget(state, bytes) {
            return Ok(None);
        }
        self.append_journal_event(event)?;
        Ok(Some(bytes))
    }

    pub(crate) fn await_action
(
        &mut self,
        run: RunId,
        state: RunState,
        ticket: ActionTicket,
    ) -> RuntimeResult<TransitionOutcome> {
        match self.prepare_action_schedule(run, &state, ticket) {
            Ok((ticket, event, projected)) => {
                self.apply_action_schedule(run, state, ticket, event, projected)
            }
            Err(error) => self
                .rollback_run_state_preserving_error("await_action", run, state, error)
                .map(|()| TransitionOutcome::Applied),
        }
    }

    fn prepare_action_schedule(
        &self,
        run: RunId,
        state: &RunState,
        ticket: ActionTicket,
    ) -> RuntimeResult<(ActionTicket, RuntimeJournalEvent, u64)> {
        let ticket = normalize_action_ticket(state, ticket)?;
        let event = RuntimeJournalEvent::ActionScheduledTicket {
            ticket,
            input: crate::shard::helpers::action_input_slot(state, ticket.step)?,
            output: crate::shard::helpers::action_output_slot(state, ticket.step)?,
            action_abi_digest: self.action_abi_digest_for_run_action(run, ticket.action)?,
        };
        let projected = self.journal_bytes_after_append(state, core::slice::from_ref(&event))?;
        Ok((ticket, event, projected))
    }

    fn apply_action_schedule(
        &mut self,
        run: RunId,
        mut state: RunState,
        ticket: ActionTicket,
        event: RuntimeJournalEvent,
        projected: u64,
    ) -> RuntimeResult<TransitionOutcome> {
        let step = state.frame.pc();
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
        state: RunState,
    ) -> RuntimeResult<TransitionOutcome> {
        let retry_step = state.frame.pc();
        match self.commit_run_failure(run, &[], retry_step, &state, BudgetGate::Enforced) {
            Ok(Some(failed)) => {
                self.fail_run_state_after_journaled(run, failed)?;
                Ok(TransitionOutcome::Applied)
            }
            Ok(None) => Ok(TransitionOutcome::journal_budget_exceeded(state)),
            Err(error) => self
                .rollback_run_state_preserving_error("fail_run_state", run, state, error)
                .map(|()| TransitionOutcome::Applied),
        }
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
