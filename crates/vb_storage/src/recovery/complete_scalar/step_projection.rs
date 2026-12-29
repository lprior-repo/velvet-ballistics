//! Project non-pending steps and their outstanding actions in workflow order.
use super::invalid;
use crate::recovery::{
    RecoveredPendingAction, RecoveredStepEntry, RecoveredStepState as S, RecoveryResult,
};
use vb_core::{CompiledNodeKind as K, CompiledWorkflow, RunFrame, StepIdx, StepState};

pub(super) fn project(
    plan: &CompiledWorkflow,
    frame: &RunFrame,
) -> RecoveryResult<(Vec<RecoveredStepEntry>, Vec<RecoveredPendingAction>)> {
    let mut steps = Vec::new();
    let mut pending_actions = Vec::new();
    for raw in 0..plan.node_count() {
        let step = StepIdx::new(raw);
        let state = match frame
            .step_state(step)
            .map_err(|e| invalid(step, e.to_string()))?
        {
            StepState::Pending => continue,
            StepState::Running => {
                if let Some(K::Do { action, .. }) = plan.node(step).map(|node| &node.kind) {
                    pending_actions.push(RecoveredPendingAction {
                        action: *action,
                        step,
                    });
                }
                S::Running
            }
            StepState::Succeeded => S::Succeeded,
            StepState::Failed => S::Failed,
            StepState::Asking => S::Asking,
            StepState::Waiting => S::Waiting,
            _ => return Err(invalid(step, "unknown scalar replay state")),
        };
        steps.push(RecoveredStepEntry { step, state });
    }
    Ok((steps, pending_actions))
}
