#![forbid(unsafe_code)]
#![cfg_attr(kani, allow(dead_code))]

use crate::ids::StepIdx;
use crate::workflow::WorkflowError;
use loop_region::visit_body_region_node;

pub use aggregate::{
    AggregateBudgetError, AggregateReservation, AggregateResourceBudget, AggregateResourceCapacity,
    AggregateResourceUsage, ShardUsageSnapshot,
};
pub use aggregate_validate::{
    check_global_quota, check_tenant_quota, release_global_quota, validate_aggregate_budget,
};
pub use compute::WholeWorkflowBudget;
pub use lifetime::{LifetimeBudgetError, RunLifetimeBudget};
pub use validate::BoundednessPolicy;
pub use validate_error::{BudgetDimension, BudgetError};

pub use remaining::{BudgetExhaustionOutcome, RemainingBudget, RemainingBudgetError};
pub(crate) use traversal_error::BudgetTraversalError;

pub fn compute_max_parallel_in_flight<'a>(
    nodes: impl IntoIterator<Item = &'a crate::workflow::CompiledNode>,
) -> Result<u16, WorkflowError> {
    let peak = parallel::compute_peak(nodes).map_err(WorkflowError::from)?;
    u16::try_from(peak).map_err(|_| WorkflowError::StepCountOverflow { actual: peak })
}

pub fn validate_step_ceilings(
    budget: &AggregateResourceBudget,
) -> Result<(), AggregateBudgetError> {
    const HARD_MAX_STEP_BUDGET_PER_TICK: u64 = 1_000_000;
    const HARD_MAX_TRANSITIONS_PER_TICK: u64 = 1_000_000;

    if budget.max_step_budget_per_tick == 0 {
        return Err(AggregateBudgetError::StepCeilingExceeded {
            requested: 0,
            limit: HARD_MAX_STEP_BUDGET_PER_TICK,
        });
    }
    if budget.max_step_budget_per_tick > HARD_MAX_STEP_BUDGET_PER_TICK {
        return Err(AggregateBudgetError::StepCeilingExceeded {
            requested: budget.max_step_budget_per_tick,
            limit: HARD_MAX_STEP_BUDGET_PER_TICK,
        });
    }

    if budget.max_transitions_per_tick == 0 {
        return Err(AggregateBudgetError::PerTickCeilingExceeded {
            requested: 0,
            limit: HARD_MAX_TRANSITIONS_PER_TICK,
        });
    }
    if budget.max_transitions_per_tick > HARD_MAX_TRANSITIONS_PER_TICK {
        return Err(AggregateBudgetError::PerTickCeilingExceeded {
            requested: budget.max_transitions_per_tick,
            limit: HARD_MAX_TRANSITIONS_PER_TICK,
        });
    }

    Ok(())
}

pub(super) fn add_dim(
    current: u64,
    requested: u64,
    resource: &'static str,
) -> Result<u64, AggregateBudgetError> {
    dimension::add_dim(
        current,
        requested,
        AggregateBudgetError::Overflow { resource },
    )
}

pub(super) fn sub_dim(
    current: u64,
    requested: u64,
    resource: &'static str,
) -> Result<u64, AggregateBudgetError> {
    dimension::sub_dim(
        current,
        requested,
        AggregateBudgetError::Underflow { resource },
    )
}

pub(super) fn check_capacity(
    resource: &'static str,
    requested: u64,
    available: u64,
) -> Result<(), AggregateBudgetError> {
    if !dimension::fits(requested, available) {
        Err(AggregateBudgetError::CapacityExceeded {
            resource,
            requested,
            available,
        })
    } else {
        Ok(())
    }
}

pub(super) fn check_policy(
    resource: &'static str,
    actual: u64,
    limit: u64,
) -> Result<(), AggregateBudgetError> {
    if !dimension::fits(actual, limit) {
        Err(AggregateBudgetError::PolicyExceeded {
            resource,
            actual,
            limit,
        })
    } else {
        Ok(())
    }
}

impl From<WorkflowError> for BudgetError {
    fn from(_err: WorkflowError) -> Self {
        BudgetError::TotalStepsExceeded {
            actual: u64::MAX,
            limit: u64::MAX,
        }
    }
}

mod aggregate;
mod aggregate_validate;
mod compute;
mod conditional_counter;
mod dimension;
mod finalize;
mod lifetime;
mod older_limits;
mod parallel;
mod small_linear;
mod traversal_error;
mod validate;
mod validate_error;

fn find_node_position(
    nodes: &[crate::workflow::CompiledNode],
    step: StepIdx,
    node_count: usize,
) -> Result<usize, BudgetTraversalError> {
    let direct_idx = step.as_usize();
    if direct_idx < node_count
        && let Some(node) = nodes.get(direct_idx)
        && node.id == step
    {
        return Ok(direct_idx);
    }

    for (position, node) in nodes.iter().enumerate() {
        if node.id == step {
            return Ok(position);
        }
    }

    if direct_idx < node_count {
        return Ok(direct_idx);
    }

    Err(BudgetTraversalError::StepOutOfBounds { step })
}

fn node_at_position(
    nodes: &[crate::workflow::CompiledNode],
    position: usize,
    step: StepIdx,
) -> Result<&crate::workflow::CompiledNode, BudgetTraversalError> {
    match nodes.get(position) {
        Some(node) => Ok(node),
        None => Err(BudgetTraversalError::StepOutOfBounds { step }),
    }
}

mod loop_body;
mod loop_region;
mod region_counter;

mod depth;
mod reachable;
mod remaining;
mod successors;
mod usage;
mod usage_arith;

mod tests_and_verification;

#[cfg(test)]
#[path = "budget/tests.rs"]
mod tests;

#[cfg(test)]
mod vb_qi37_2_4_state8_tests;

#[cfg(test)]
mod depth_overflow_tests {

    use super::BudgetTraversalError;
    use super::depth::compute_child_depth;
    use crate::workflow::CompiledNodeKind;

    #[test]
    fn compute_child_depth_returns_depth_overflow_carrying_actual_depth()
    -> Result<(), Box<dyn std::error::Error>> {
        let kind = CompiledNodeKind::ForEachStart {
            input: crate::ids::SlotIdx::new(0),
            item_slot: crate::ids::SlotIdx::new(1),
            limit: 1.into(),
            body: crate::ids::StepIdx::new(0),
            done: crate::ids::StepIdx::new(0),
        };
        let mut max_nesting_depth: u16 = 0;
        let err = compute_child_depth(&kind, u16::MAX, &mut max_nesting_depth)
            .err()
            .ok_or("u16::MAX + 1 must overflow")?;
        match err {
            BudgetTraversalError::DepthOverflow { depth } => {
                check_assert_eq!(
                    depth,
                    u16::MAX,
                    "DepthOverflow must carry the actual pre-overflow depth"
                );
            }
            other => {
                let msg = format!(
                    "expected BudgetTraversalError::DepthOverflow {{ depth: u16::MAX }}, got {other:?}"
                );
                return Err(msg.into());
            }
        }
        Ok(())
    }

    #[test]
    fn compute_child_depth_does_not_emit_step_count_overflow_at_u16_max()
    -> Result<(), Box<dyn std::error::Error>> {
        let kind = CompiledNodeKind::RepeatStart {
            max_attempts: 1.into(),
            body: crate::ids::StepIdx::new(0),
            done: crate::ids::StepIdx::new(0),
        };
        let mut max_nesting_depth: u16 = 0;
        let err = compute_child_depth(&kind, u16::MAX, &mut max_nesting_depth)
            .err()
            .ok_or("u16::MAX + 1 must overflow")?;
        check_condition!(
            !matches!(err, BudgetTraversalError::StepCountOverflow { .. }),
            "depth overflow must not be misclassified as StepCountOverflow (CB-004)"
        );
        Ok(())
    }

    #[test]
    fn depth_overflow_converts_to_workflow_error_carrying_actual_depth() {
        let err: crate::workflow::WorkflowError =
            BudgetTraversalError::DepthOverflow { depth: 42 }.into();
        match err {
            crate::workflow::WorkflowError::DepthOverflow { depth } => {
                assert_eq!(depth, 42, "From conversion must preserve depth");
            }
            other => {
                let msg =
                    format!("expected WorkflowError::DepthOverflow {{ depth: 42 }}, got {other:?}");
                debug_assert!(false, "{msg}");
            }
        }
    }
}
