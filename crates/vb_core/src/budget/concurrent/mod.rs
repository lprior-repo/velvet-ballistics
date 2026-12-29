#![forbid(unsafe_code)]

use crate::budget::{BudgetTraversalError, WholeWorkflowBudget};
use crate::ids::StepIdx;
use crate::workflow::{CompiledNode, CompiledNodeKind as K, ResourceContract};

mod choice_peak;
mod compose;
mod engine;
mod lane_bounds;
#[cfg(test)]
mod lane_bounds_tests;
mod loop_width;
mod metrics;
mod output;
mod scope;

pub(super) fn contains_new_nodes<'a>(mut nodes: impl Iterator<Item = &'a CompiledNode>) -> bool {
    nodes.any(|node| {
        matches!(
            node.kind,
            K::ForEachConcurrentStart { .. }
                | K::TogetherConcurrentStart { .. }
                | K::FirstSuccessStart { .. }
                | K::ConcurrentLaneEnd { .. }
                | K::ConcurrentGroupJoin { .. }
        )
    })
}

pub(super) fn has_composed_gather_limits(nodes: &[CompiledNode]) -> bool {
    let gathers = nodes
        .iter()
        .filter(|node| matches!(node.kind, K::CollectStart { .. }))
        .count();
    crate::budget::graph_domain::compose_gathers(
        gathers,
        gathers == 1 && has_repeated_enclosure(nodes),
    )
}

/// Whether an action stands in a plan with a loop, so that one step may issue many tickets.
pub(in crate::budget) fn repeats_actions(nodes: &[CompiledNode]) -> bool {
    let looped = has_repeated_enclosure(nodes)
        || nodes
            .iter()
            .any(|node| matches!(node.kind, K::CollectStart { .. }));
    looped && nodes.iter().any(|node| matches!(node.kind, K::Do { .. }))
}

pub(in crate::budget) fn composed_action_tickets(
    nodes: &[CompiledNode],
    entry: StepIdx,
) -> Result<u64, BudgetTraversalError> {
    engine::analyze(nodes, entry).map(|metrics| metrics.actions)
}

fn has_repeated_enclosure(nodes: &[CompiledNode]) -> bool {
    nodes.iter().any(|node| {
        matches!(
            node.kind,
            K::ForEachStart { .. } | K::ReduceStart { .. } | K::RepeatStart { .. }
        )
    })
}

pub(super) fn composed_gather_limits(
    nodes: &[CompiledNode],
    entry: StepIdx,
) -> Result<(u32, u32), BudgetTraversalError> {
    let metrics = engine::analyze(nodes, entry)?;
    let pages =
        u32::try_from(metrics.pages).map_err(|_| BudgetTraversalError::StepCountOverflow {
            actual: metrics.pages,
        })?;
    let items =
        u32::try_from(metrics.items).map_err(|_| BudgetTraversalError::StepCountOverflow {
            actual: metrics.items,
        })?;
    Ok((pages, items))
}

pub(super) fn compute(
    nodes: &[CompiledNode],
    entry: StepIdx,
    contract: &ResourceContract,
) -> Result<WholeWorkflowBudget, BudgetTraversalError> {
    output::budget(engine::analyze(nodes, entry)?, contract)
}

fn roots(nodes: &[CompiledNode]) -> Vec<&CompiledNode> {
    let mut incoming = std::collections::HashSet::new();
    for node in nodes {
        let mut targets = Vec::new();
        crate::budget::successors::push_successor_targets(&node.kind, &mut targets);
        targets.extend(node.routing.next.step());
        targets.extend(node.routing.error.handler());
        incoming.extend(targets);
    }
    nodes
        .iter()
        .filter(|node| !incoming.contains(&node.id))
        .collect()
}

pub(super) fn peak(nodes: &[CompiledNode]) -> Result<u64, BudgetTraversalError> {
    let mut roots = roots(nodes).into_iter();
    let entry = nodes
        .first()
        .ok_or(BudgetTraversalError::EntryOutOfBounds {
            entry: StepIdx::new(0),
        })?
        .id;
    let first = roots.next().ok_or(BudgetTraversalError::JumpCycle {
        step: entry,
        target: entry,
    })?;
    let initial = u64::from(engine::analyze(nodes, first.id)?.parallel);
    roots.try_fold(initial, |peak, node| {
        engine::analyze(nodes, node.id).map(|metrics| peak.max(u64::from(metrics.parallel)))
    })
}
