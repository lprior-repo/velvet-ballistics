#![forbid(unsafe_code)]

use vb_core::action::ActionTicket;
use vb_core::frame::StepState;
use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::workflow::CompiledNodeKind;

use crate::shard::ticket_kernel::{self, AttemptVerdict};
use crate::{RuntimeError, RuntimeResult};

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

pub fn action_input_slot(
    state: &crate::shard::types::RunState,
    step: StepIdx,
) -> RuntimeResult<SlotIdx> {
    let Some(node) = state.workflow.node(step) else {
        return Err(RuntimeError::InvalidActionCompletion);
    };
    match node.kind {
        CompiledNodeKind::Do { input, .. } => Ok(input),
        _ => Err(RuntimeError::InvalidActionCompletion),
    }
}

pub fn action_output_slot(
    state: &crate::shard::types::RunState,
    step: StepIdx,
) -> RuntimeResult<SlotIdx> {
    state
        .workflow
        .node(step)
        .and_then(|node| node.output.slot())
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

/// The ticket as the attempt that follows what its call had reached.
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

pub fn advance_after_action_completion(
    state: &mut crate::shard::types::RunState,
    step: StepIdx,
) -> RuntimeResult<()> {
    let Some(node) = state.workflow.node(step) else {
        return Err(RuntimeError::InvalidActionCompletion);
    };
    match node.routing.next.step() {
        Some(next) => {
            state
                .frame
                .set_pc(next)
                .map_err(|_| RuntimeError::InvalidActionCompletion)?;
            Ok(())
        }
        None => Ok(()),
    }
}

pub fn record_scheduled_attempt(state: &mut crate::shard::types::RunState, ticket: ActionTicket) {
    if let Some(attempt) = state.action_attempts.get_mut(ticket.step.as_usize()) {
        *attempt = ticket_kernel::recorded_attempt(*attempt, ticket.attempt);
    }
}

/// Schedules a ticket as the next attempt of the call it goes on with. A new call of the step
/// has all its attempts before it, whatever the calls before it used. A refusal changes nothing.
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
