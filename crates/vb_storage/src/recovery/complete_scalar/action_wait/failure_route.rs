use super::{RecoveryResult, invalid};
use vb_core::{CompiledWorkflow, RunFrame, SlotValue, StepIdx};

pub(super) fn route_action_failure(
    plan: &CompiledWorkflow,
    frame: &mut RunFrame,
    failed: StepIdx,
) -> RecoveryResult<()> {
    let node = plan
        .node(failed)
        .ok_or_else(|| invalid(failed, "failed action node missing"))?;
    let Some(handler) = node.routing.error.handler() else {
        return Ok(());
    };
    if let Some(slot) = plan.resolved_error_slot(node) {
        frame
            .write_slot(slot, SlotValue::I64(i64::from(failed.get())))
            .map_err(|error| invalid(failed, error.to_string()))?;
    }
    vb_core::engine::abandon_together_scopes(plan, frame, failed, handler)
        .map_err(|error| invalid(failed, error.to_string()))?;
    frame
        .set_pc(handler)
        .map_err(|error| invalid(failed, error.to_string()))
}
