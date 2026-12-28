#![forbid(unsafe_code)]

use super::BoundednessPolicy;
use super::compute::concurrent::{composed_action_tickets, repeats_actions};
use super::older_limits::{self, ActionLimits};
use crate::ids::StepIdx;
use crate::workflow::{CompiledNode, CompiledNodeKind as K, ResourceContract};

const CEILING: ActionLimits = ActionLimits {
    tickets: BoundednessPolicy::DEFAULT.absolute_max_action_tickets,
    cost: BoundednessPolicy::DEFAULT.absolute_max_cost_units,
};

/// The limits of a plan whose action steps, each counted once, need `once`. It never fails:
/// older releases counted once, so a refusal here strands the runs they admitted.
pub(super) fn limits(
    nodes: &[CompiledNode],
    entry: StepIdx,
    contract: &ResourceContract,
    once: ActionLimits,
) -> ActionLimits {
    if !repeats_actions(nodes) {
        return once;
    }
    let tickets = composed_action_tickets(nodes, entry).unwrap_or_else(|_| most_tickets(nodes));
    let attempts = u64::from(contract.max_retry_attempts).saturating_add(1);
    let passes = ActionLimits {
        tickets: u32::try_from(tickets).unwrap_or(u32::MAX),
        cost: tickets.saturating_mul(attempts),
    };
    older_limits::held(once, passes, CEILING)
}

/// Every action step times the passes of the loops around it. The walk of
/// `composed_action_tickets` is exact but follows forward edges only; this bound holds for
/// any way back, because it ends a loop too late rather than too early.
fn most_tickets(nodes: &[CompiledNode]) -> u64 {
    let mut open: Vec<(StepIdx, u64)> = Vec::new();
    let mut total = 0_u64;
    for node in nodes {
        while open.last().is_some_and(|(done, _)| *done <= node.id) {
            open.pop();
        }
        let passes = open.last().map_or(1, |(_, passes)| *passes);
        if matches!(node.kind, K::Do { .. }) {
            total = total.saturating_add(passes);
        }
        if let Some((done, limit)) = opened_loop(&node.kind) {
            open.push((done, passes.saturating_mul(limit.max(1))));
        }
    }
    total
}

fn opened_loop(kind: &K) -> Option<(StepIdx, u64)> {
    match kind {
        K::ForEachStart { limit, done, .. } | K::CollectStart { limit, done, .. } => {
            Some((*done, u64::from(limit.get())))
        }
        K::ReduceStart { limit, done, .. } => Some((*done, u64::from(*limit))),
        K::RepeatStart {
            max_attempts, done, ..
        } => Some((*done, u64::from(max_attempts.get()))),
        _ => None,
    }
}
