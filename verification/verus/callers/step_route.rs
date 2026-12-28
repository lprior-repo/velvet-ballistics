const CALLS: [&str; 4] = ["step_route::contracted", "step_route::route_error", "step_route::success", "step_route::retry"];

#[path = "crates/vb_runtime/src/engine/execute/handlers_suspend.rs"]
mod handlers_suspend_pins {
fn execute_context_action(
    ctx: &ActionDispatchContext<'_>,
    action: ActionId,
    input: SlotIdx,
    node_id: StepIdx,
    seq: SeqNo,
) -> RuntimeEngineResult<RuntimeSignal> {
    if !super::super::step_route::contracted(ctx.contracts.len()) {
        execute_without_contract(ctx, action, input, node_id, seq)
    } else {
        execute_with_contract(ctx, action, input, node_id, seq)
    }
}

}

#[path = "crates/vb_runtime/src/engine/execute/dispatch.rs"]
mod dispatch_pins {
fn execute_node_with_policy<P: BodyEntryPolicy>(
    mut ctx: NodeDispatchContext<'_>,
) -> RuntimeEngineResult<RuntimeSignal> {
    let family = dispatch_family(&ctx.node.kind);
    let result = dispatch_kind::<P>(&mut ctx, family);
    if !super::super::step_route::route_error(
        family == DispatchFamily::ActionSignal,
        routes_action_error(&ctx.node.kind),
    ) {
        return result;
    }
    route_dispatch_error(&mut ctx, result)
}

fn routes_action_error(kind: &CompiledNodeKind) -> bool {
    matches!(
        kind,
        CompiledNodeKind::WaitUntil { .. }
            | CompiledNodeKind::WaitEvent { .. }
            | CompiledNodeKind::Ask { .. }
            | CompiledNodeKind::AskResume { .. }
    )
}

}

#[path = "crates/vb_runtime/src/engine/drive/transitions.rs"]
mod transitions_pins {
pub(super) const fn signal_is_success(signal: &RuntimeSignal) -> bool {
    super::super::step_route::success(
        matches!(signal, RuntimeSignal::Continue),
        matches!(signal, RuntimeSignal::Finished(_)),
    )
}

}

#[path = "crates/vb_runtime/src/primitives/retry.rs"]
mod retry_pins {
pub fn is_failure_retriable(failure: &ActionFailure, retry_safety: RetrySafety) -> bool {
    crate::engine::step_route::retry(
        matches!(retry_safety, RetrySafety::Safe | RetrySafety::KeyRequired),
        failure.retry_policy == vb_core::action::RetryPolicy::Retryable,
    )
}

}
