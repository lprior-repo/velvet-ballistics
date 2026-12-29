use crate::shard::helpers::retry_rule::Start;

impl Shard {
    /// Check the frame without committing a retry, journal row or fence.
    /// Keep the original ticket for ownership and transport, not the raised copy.
    pub(crate) fn preflight_ipc_failure(
        &self,
        ticket: ActionTicket,
        failure: &ActionFailure,
    ) -> RuntimeResult<()> {
        let planned = self.ticket_with_retry_capacity(ticket, failure.retry_policy)?;
        let state = self
            .run_state_get(ticket.run)
            .ok_or(RuntimeError::RunNotFound)?;
        preflight_action_failure(state, planned, failure).map(|_| ())
    }
}

pub(crate) struct ActionFailurePreflight {
    ticket: ActionTicket,
    outcome: ActionFailureOutcome,
    next_attempt: u16,
    delay_ms: u64,
    handler_pc: Option<StepIdx>,
    error_slot: Option<SlotIdx>,
}

pub(crate) fn preflight_action_failure(
    state: &RunState,
    ticket: ActionTicket,
    failure: &ActionFailure,
) -> RuntimeResult<ActionFailurePreflight> {
    use crate::shard::helpers::failure_route::{Route, route};
    crate::shard::helpers::validate_action_completion(state, ticket)?;
    let retry = preflight_retry_outcome(state, ticket, failure)?;
    let handler =
        crate::shard::helpers::find_error_handler_for_failure(&state.workflow, ticket.step);
    match (
        route(retry.as_ref().map(|plan| plan.next_attempt), handler.is_some()),
        retry,
        handler,
    ) {
        (Route::Again(_), Some(plan), _) => Ok(plan),
        (Route::Handler, _, Some((handler, error_slot))) => {
            preflight_failure_handler(state, ticket, handler, error_slot)
        }
        _ => Ok(run_failure_preflight(ticket)),
    }
}

fn preflight_retry_outcome(
    state: &RunState,
    ticket: ActionTicket,
    failure: &ActionFailure,
) -> RuntimeResult<Option<ActionFailurePreflight>> {
    if failure.retry_policy != VbCoreRetryPolicy::Retryable
        || !failure.code.is_transient()
        || !crate::shard::helpers::retry_metadata_exists(state, ticket.step)
    {
        return Ok(None);
    }
    let policy = crate::shard::helpers::retry_policy_after_action(state, ticket.step)?;
    validate_retry_attempt(ticket, policy.max_attempts)?;
    let current = action_attempt(state, ticket.step)?;
    let Some(next_attempt) =
        vb_core::action::retry::next_attempt(current, ticket.attempt, policy.max_attempts)
    else {
        return Ok(None);
    };
    validate_retry_apply(state, ticket.step)?;
    Ok(Some(retry_now_preflight(
        ticket,
        next_attempt,
        policy.base_delay_ms,
    )))
}

fn retry_now_preflight(
    ticket: ActionTicket,
    next_attempt: u16,
    delay_ms: u64,
) -> ActionFailurePreflight {
    ActionFailurePreflight {
        ticket,
        outcome: ActionFailureOutcome::RetryNow,
        next_attempt,
        delay_ms,
        handler_pc: None,
        error_slot: None,
    }
}

fn validate_retry_attempt(ticket: ActionTicket, max: u16) -> RuntimeResult<()> {
    if !vb_core::action::retry::valid_ticket(ticket.attempt, max) {
        return Err(RuntimeError::AttemptBeyondMax {
            attempt: ticket.attempt,
            max,
        });
    }
    Ok(())
}

fn action_attempt(state: &RunState, step: StepIdx) -> RuntimeResult<u16> {
    state
        .action_attempts
        .get(step.as_usize())
        .copied()
        .ok_or(RuntimeError::InvalidActionCompletion)
}

fn preflight_failure_handler(
    state: &RunState,
    ticket: ActionTicket,
    handler: StepIdx,
    error_slot: Option<SlotIdx>,
) -> RuntimeResult<ActionFailurePreflight> {
    validate_handler_apply(state, ticket.step, handler, error_slot)?;
    Ok(ActionFailurePreflight {
        ticket,
        outcome: ActionFailureOutcome::DriveHandler,
        next_attempt: 0,
        delay_ms: 0,
        handler_pc: Some(handler),
        error_slot,
    })
}

fn run_failure_preflight(ticket: ActionTicket) -> ActionFailurePreflight {
    ActionFailurePreflight {
        ticket,
        outcome: ActionFailureOutcome::FailRun,
        next_attempt: 0,
        delay_ms: 0,
        handler_pc: None,
        error_slot: None,
    }
}

pub(crate) fn apply_action_failure_preflight(
    state: &mut RunState,
    preflight: &ActionFailurePreflight,
) -> RuntimeResult<()> {
    let tried_again = preflight.outcome == ActionFailureOutcome::RetryNow;
    state.registered_execution = state.registered_execution.after_settled(tried_again);
    match preflight.outcome {
        ActionFailureOutcome::RetryNow => apply_retry_failure(state, preflight),
        ActionFailureOutcome::DriveHandler => apply_handler_failure(state, preflight),
        ActionFailureOutcome::FailRun => Ok(()),
    }
}

fn apply_retry_failure(
    state: &mut RunState,
    preflight: &ActionFailurePreflight,
) -> RuntimeResult<()> {
    if let Some(slot) = state
        .action_attempts
        .get_mut(preflight.ticket.step.as_usize())
    {
        *slot = preflight.next_attempt;
    }
    state
        .frame
        .mark_waiting(preflight.ticket.step)
        .map_err(|_| RuntimeError::InvalidActionCompletion)?;
    state
        .frame
        .set_pc(preflight.ticket.step)
        .map_err(|_| RuntimeError::InvalidActionCompletion)
}

fn apply_handler_failure(
    state: &mut RunState,
    preflight: &ActionFailurePreflight,
) -> RuntimeResult<()> {
    let handler = failure_handler_target(preflight)?;
    state
        .frame
        .mark_failed(preflight.ticket.step)
        .map_err(|_| RuntimeError::InvalidActionCompletion)?;
    write_failure_slot(state, preflight.ticket.step, preflight.error_slot)?;
    abandon_failed_together_scopes(state, preflight.ticket.step, handler)?;
    state
        .frame
        .set_pc(handler)
        .map_err(|_| RuntimeError::InvalidActionCompletion)
}

fn failure_handler_target(preflight: &ActionFailurePreflight) -> RuntimeResult<StepIdx> {
    preflight
        .handler_pc
        .ok_or(RuntimeError::UnsupportedOperation {
            operation: "drive_handler_missing_target",
        })
}

fn abandon_failed_together_scopes(
    state: &mut RunState,
    step: StepIdx,
    handler: StepIdx,
) -> RuntimeResult<()> {
    vb_core::engine::abandon_together_scopes(&state.workflow, &mut state.frame, step, handler)
        .map_err(|_| RuntimeError::InvalidActionCompletion)
}

fn validate_retry_apply(state: &RunState, step: StepIdx) -> RuntimeResult<()> {
    validate_step_index(state, step)?;
    if state.action_attempts.get(step.as_usize()).is_none() {
        return Err(RuntimeError::InvalidActionCompletion);
    }
    Ok(())
}

fn validate_handler_apply(
    state: &RunState,
    failed: StepIdx,
    handler: StepIdx,
    error_slot: Option<SlotIdx>,
) -> RuntimeResult<()> {
    validate_step_index(state, failed)?;
    validate_step_index(state, handler)?;
    vb_core::engine::abandoned_together_count(&state.workflow, &state.frame, failed, handler)
        .map_err(|_| RuntimeError::InvalidActionCompletion)?;
    if state
        .frame
        .step_state(failed)
        .map_err(|_| RuntimeError::InvalidActionCompletion)?
        != vb_core::frame::StepState::Running
    {
        return Err(RuntimeError::InvalidActionCompletion);
    }
    if let Some(slot) = error_slot {
        validate_slot_index(state, slot)?;
    }
    Ok(())
}

fn validate_step_index(state: &RunState, step: StepIdx) -> RuntimeResult<()> {
    if step.as_usize() >= usize::from(state.frame.step_count()) {
        return Err(RuntimeError::InvalidActionCompletion);
    }
    Ok(())
}

fn validate_slot_index(state: &RunState, slot: SlotIdx) -> RuntimeResult<()> {
    if slot.as_usize() >= usize::from(state.frame.slot_count()) {
        return Err(RuntimeError::InvalidActionCompletion);
    }
    Ok(())
}

fn write_failure_slot(
    state: &mut RunState,
    step: StepIdx,
    error_slot: Option<SlotIdx>,
) -> RuntimeResult<()> {
    match error_slot {
        Some(slot) => state
            .frame
            .write_slot(slot, vb_core::value::SlotValue::I64(i64::from(step.get())))
            .map_err(|_| RuntimeError::InvalidActionCompletion),
        None => Ok(()),
    }
}

fn retry_start(preflight: &ActionFailurePreflight, own_rule: bool) -> Start {
    crate::shard::helpers::retry_rule::start(
        preflight.outcome == ActionFailureOutcome::RetryNow,
        preflight.delay_ms,
        own_rule,
    )
}
