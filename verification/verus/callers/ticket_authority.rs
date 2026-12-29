const CALLS: [&str; 7] = ["ticket_kernel::judge_attempt", "ticket_kernel::in_bounds", "ticket_kernel::scheduled_attempt", "ticket_kernel::recorded_attempt", "ticket_kernel::from_earlier_run_attempt", "ticket_kernel::from_earlier_action_attempt", "ticket_kernel::closes_step"];

#[path = "crates/vb_runtime/src/shard/helpers/action.rs"]
mod action {

pub fn validate_action_completion(
    state: &crate::shard::types::RunState,
    ticket: ActionTicket,
) -> RuntimeResult<()> {
    validate_recorded_attempt(state, ticket)?;
    let step_runs = state.frame.step_state(ticket.step) == Ok(StepState::Running);
    let action = state
        .workflow
        .node(ticket.step)
        .and_then(|node| match node.kind {
            CompiledNodeKind::Do { action, .. } => Some(action.get()),
            _ => None,
        });
    ticket_kernel::closes_step(step_runs, action, ticket.action.get())
        .then_some(())
        .ok_or(RuntimeError::InvalidActionCompletion)
}

fn validate_recorded_attempt(
    state: &crate::shard::types::RunState,
    ticket: ActionTicket,
) -> RuntimeResult<()> {
    let current_run = state.run_attempt.get();
    // A step without a counter has started no attempt.
    let current = state
        .action_attempts
        .get(ticket.step.as_usize())
        .copied()
        .unwrap_or(0);
    let verdict = ticket_kernel::judge_attempt(
        ticket.run_attempt,
        current_run,
        ticket.attempt,
        ticket.capacity,
        current,
    );
    validate_ticket_attempt(verdict, ticket, current_run, current)
}

fn validate_ticket_attempt(
    verdict: AttemptVerdict,
    ticket: ActionTicket,
    current_run: u16,
    current: u16,
) -> RuntimeResult<()> {
    match verdict {
        AttemptVerdict::Current => Ok(()),
        AttemptVerdict::StaleRun => Err(RuntimeError::StaleAttempt {
            incoming: ticket.run_attempt,
            current: current_run,
        }),
        AttemptVerdict::OutOfBounds => Err(RuntimeError::AttemptBeyondMax {
            attempt: ticket.attempt,
            max: ticket.capacity,
        }),
        AttemptVerdict::StaleAttempt => Err(RuntimeError::StaleAttempt {
            incoming: ticket.attempt,
            current,
        }),
        AttemptVerdict::Unknown => Err(RuntimeError::InvalidActionCompletion),
    }
}

pub fn normalize_scheduled_ticket(
    state: &crate::shard::types::RunState,
    ticket: ActionTicket,
) -> RuntimeResult<ActionTicket> {
    let current = state
        .action_attempts
        .get(ticket.step.as_usize())
        .copied()
        .ok_or(RuntimeError::InvalidActionCompletion)?;
    ticket_behind(current, ticket)
}

pub(super) fn ticket_behind(reached: u16, ticket: ActionTicket) -> RuntimeResult<ActionTicket> {
    let (attempt, fits) =
        ticket_kernel::scheduled_attempt(reached, ticket.attempt, ticket.capacity);
    if !fits {
        return Err(RuntimeError::AttemptBeyondMax {
            attempt,
            max: ticket.capacity,
        });
    }
    Ok(ActionTicket { attempt, ..ticket })
}

pub(crate) fn schedule_call(
    state: &mut crate::shard::types::RunState,
    ticket: ActionTicket,
    goes_on: bool,
) -> RuntimeResult<ActionTicket> {
    let ticket = super::scheduled_ticket(state, ticket, goes_on)?;
    if !goes_on && let Some(attempt) = state.action_attempts.get_mut(ticket.step.as_usize()) {
        *attempt = 0;
    }
    record_scheduled_attempt(state, ticket);
    Ok(ticket)
}

pub fn record_scheduled_attempt(state: &mut crate::shard::types::RunState, ticket: ActionTicket) {
    if let Some(attempt) = state.action_attempts.get_mut(ticket.step.as_usize()) {
        *attempt = ticket_kernel::recorded_attempt(*attempt, ticket.attempt);
    }
}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_004.rs"]
mod chunk_004 {
impl Shard {
    pub(crate) fn require_pending_action_ownership(
        &self,
        ticket: ActionTicket,
    ) -> RuntimeResult<()> {
        if !self.run_state_contains(ticket.run) {
            return Err(RuntimeError::RunNotFound);
        }
        self.require_closed_action_gates(ticket.run)?;
        match self.pending_action_get(ticket.run) {
            Some(pending) if pending.same_invocation(&ticket) => {
                self.require_current_fencing_token(ticket)
            }
            Some(pending) if self.stale_run_attempt(ticket, pending) => {
                Err(RuntimeError::StaleAttempt {
                    incoming: ticket.run_attempt,
                    current: pending.run_attempt,
                })
            }
            Some(pending) if self.stale_action_attempt(ticket, pending) => {
                Err(RuntimeError::StaleAttempt {
                    incoming: ticket.attempt,
                    current: pending.attempt,
                })
            }
            Some(_) | None => Err(RuntimeError::InvalidActionCompletion),
        }
    }

    fn stale_run_attempt(&self, ticket: ActionTicket, pending: ActionTicket) -> bool {
        crate::shard::ticket_kernel::from_earlier_run_attempt(
            invocation(ticket),
            invocation(pending),
        ) && self
            .run_state_get(ticket.run)
            .is_some_and(|state| state.run_attempt.get() == pending.run_attempt)
            && vb_core::action::action_ticket_has_valid_key(ticket)
    }

    fn stale_action_attempt(&self, ticket: ActionTicket, pending: ActionTicket) -> bool {
        crate::shard::ticket_kernel::from_earlier_action_attempt(
            invocation(ticket),
            invocation(pending),
        ) && vb_core::action::action_ticket_has_valid_key(ticket)
    }
}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_004.rs"]
mod chunk_004 {

fn invocation(ticket: ActionTicket) -> crate::shard::ticket_kernel::Invocation {
    crate::shard::ticket_kernel::Invocation {
        run: ticket.run.get(),
        step: ticket.step.get(),
        action: ticket.action.get(),
        sequence: ticket.seq.get(),
        run_attempt: ticket.run_attempt,
        attempt: ticket.attempt,
        capacity: ticket.capacity,
    }
}
}
