const CALLS: [&str; 1] = ["input_scope::immediate_left"];

#[path = "crates/vb_runtime/src/runtime/recovery_product/immediate_retry.rs"]
mod immediate_retry {
fn remaining_immediate_retry(
    failed: &FailedAction,
    workflow: &CompiledWorkflow,
) -> RuntimeResult<Option<ActionTicket>> {
    let Some(node) = workflow.node(failed.step) else {
        return Ok(None);
    };
    let (Some(policy), Some(ticket)) = (node.retry, failed.ticket) else {
        return Ok(None);
    };
    let action = match node.kind {
        CompiledNodeKind::Do { action, .. } => Some(action.get()),
        _ => None,
    };
    let limit = policy.max_attempts;
    let advances = vb_core::action::retry::can_advance(ticket.attempt, limit);
    let delay = policy.delay_ms;
    let failed_id = failed.action.get();
    match input_scope::immediate_left(delay, action, failed_id, ticket.capacity, limit, advances) {
        Remaining::None => Ok(None),
        Remaining::CapacityMismatch => Err(super::attempts::action_capacity_mismatch()),
        Remaining::Retry => Ok(Some(ticket)),
    }
}
}
