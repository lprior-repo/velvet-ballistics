const CALLS: [&str; 1] = ["failure_route::route"];

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_003_chunks/chunk_002_failure_preflight.rs"]
mod chunk_002_failure_preflight {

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
}
