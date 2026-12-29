use super::{RunState, RuntimeEngineResult, require_within, with_loop_tickets};
use crate::shard::Issued;
use vb_core::AggregateResourceBudget;

pub(super) fn check_limits(
    state: &RunState,
    issued: Issued,
    budget: AggregateResourceBudget,
) -> RuntimeEngineResult<()> {
    if issued.tickets <= u64::from(budget.max_action_tickets)
        && issued.cost <= budget.max_cost_units
    {
        return Ok(());
    }
    let budget = with_loop_tickets(state, budget);
    require_within(
        "action_tickets",
        issued.tickets,
        ticket_limit(state, &budget),
    )?;
    require_within("cost_units", issued.cost, budget.max_cost_units)
}

pub(super) fn recorded_attempt(state: &RunState, step: vb_core::ids::StepIdx) -> u16 {
    state
        .action_attempts
        .get(step.as_usize())
        .copied()
        .unwrap_or_default()
}

/// A `RetryCheck` runs its body again as a new call, which the plan counts as cost only.
fn ticket_limit(state: &RunState, budget: &AggregateResourceBudget) -> u64 {
    let repeats = (0..state.workflow.node_count())
        .filter_map(|step| state.workflow.node(vb_core::ids::StepIdx::new(step)))
        .any(|node| matches!(node.kind, vb_core::CompiledNodeKind::RetryCheck { .. }));
    if repeats {
        budget.max_cost_units
    } else {
        u64::from(budget.max_action_tickets)
    }
}
