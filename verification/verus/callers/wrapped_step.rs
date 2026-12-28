const CALLS: [&str; 1] = ["wrapped_step::answers_for"];

#[path = "crates/vb_core/src/engine/action_failure_route.rs"]
mod action_failure_route {
pub fn find_error_handler_for_failure(
    workflow: &CompiledWorkflow,
    failed: StepIdx,
) -> Option<(StepIdx, Option<SlotIdx>)> {
    if let Some(node) = workflow.node(failed)
        && let ErrorRouting::Handler {
            handler,
            error_slot,
        } = node.routing.error
    {
        return Some((handler, error_slot));
    }
    if let Some(route) = wrapper_route(workflow, failed, failed) {
        return Some(route);
    }
    if let Some(raw) = failed.get().checked_sub(1)
        && let Some(route) = wrapper_route(workflow, StepIdx::new(raw), failed)
    {
        return Some(route);
    }
    (0..workflow.node_count()).find_map(|raw| wrapper_route(workflow, StepIdx::new(raw), failed))
}

fn wrapper_route(
    workflow: &CompiledWorkflow,
    candidate: StepIdx,
    failed: StepIdx,
) -> Option<(StepIdx, Option<SlotIdx>)> {
    match workflow.node(candidate)?.kind {
        CompiledNodeKind::ErrorHandler {
            body,
            handler,
            error_slot,
        } if wrapped_step::answers_for(candidate.get(), body.get(), failed.get()) => {
            Some((handler, error_slot.slot()))
        }
        _ => None,
    }
}

}
