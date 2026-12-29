#![forbid(unsafe_code)]

use super::node::CompiledNode;
use super::step_edge::step_edge_allowed;
use super::traversal::collect_node_targets;
use super::{CompiledNodeKind, CompiledWorkflow};
use crate::ids::StepIdx;

/// Every step the plan reaches directly from `step`: continuation, error
/// handler, loop and branch targets, plus the owner's lane targets for a
/// concurrent lane end, because a lane re-arms its owner's body.
#[must_use]
pub fn control_successors(workflow: &CompiledWorkflow, step: StepIdx) -> Vec<StepIdx> {
    control_successors_parts(&workflow.to_parts(), step)
}

#[must_use]
pub fn control_successors_parts(parts: &super::WorkflowParts, step: StepIdx) -> Vec<StepIdx> {
    let mut targets = Vec::new();
    let Some(node) = parts.nodes.get(step.as_usize()) else {
        return targets;
    };
    push_node_successors(node, &mut targets);
    if let CompiledNodeKind::ConcurrentLaneEnd { owner, .. } = &node.kind
        && let Some(owner_node) = parts.nodes.get(owner.as_usize())
    {
        push_node_successors(owner_node, &mut targets);
    }
    targets
}

fn push_node_successors(node: &CompiledNode, targets: &mut Vec<StepIdx>) {
    targets.extend(node.routing.next.step());
    targets.extend(node.routing.error.handler());
    collect_node_targets(&node.kind, targets);
}

/// Whether the plan permits replay to move from `previous` to `next`.
#[must_use]
pub fn plan_step_transition_allowed(
    workflow: &CompiledWorkflow,
    previous: StepIdx,
    next: StepIdx,
) -> bool {
    let successor_found = control_successors(workflow, previous).contains(&next);
    step_edge_allowed(previous.get(), next.get(), successor_found)
}

/// Conditional successor of a failed expression, never an ordinary control edge.
/// Use validated lane membership rather than assuming numeric ranges are scopes.
#[must_use]
pub fn first_success_fallback(plan: &CompiledWorkflow, failed: StepIdx) -> Option<StepIdx> {
    if !matches!(plan.node(failed)?.kind, CompiledNodeKind::EvalExpr { .. }) {
        return None;
    }
    let owners = super::concurrent_ownership::owners(&plan.to_parts()).ok()?;
    let (owner, entry) = (*owners.get(failed.as_usize())?)?;
    let CompiledNodeKind::FirstSuccessStart { branches, .. } = &plan.node(owner)?.kind else {
        return None;
    };
    let mut lanes = branches.iter().copied();
    lanes.find(|lane| *lane == entry)?;
    lanes.next()
}
