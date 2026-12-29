#![forbid(unsafe_code)]

use crate::budget::finalize;
use crate::ids::StepIdx;
use crate::workflow::{ResourceContract, WorkflowError};

use super::BudgetTraversalError;
use super::depth::compute_structural_depth;
use super::loop_body::count_total_steps;
use super::older_limits::ActionLimits;
use super::reachable::compute_reachable_metrics;
use super::small_linear::SmallLinearGraph;
use super::successors::bounded_tracking_vec;

#[path = "concurrent/mod.rs"]
pub(super) mod concurrent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WholeWorkflowBudget {
    pub max_total_steps: u64,
    pub max_total_slots: u64,
    pub max_fanout: u16,
    pub max_nesting_depth: u16,
    pub max_steps_executable: u32,
    pub max_action_tickets: u32,
    pub max_parallel_in_flight: u16,
    pub max_retries_per_action: u16,
    pub max_gather_pages: u32,
    pub max_gather_items: u32,
    pub max_for_each_iterations: u32,
    pub max_together_branches: u16,
    pub max_repeat_attempts: u16,
    pub max_run_time_seconds: u64,
    pub max_result_bytes: u32,
    pub max_total_slots_written: u32,
    pub max_timer_entries: u32,
    pub max_trace_events: u64,
    pub max_journal_batch_bytes: u32,
    pub max_queue_depth: u32,
    pub max_ipc_payload_bytes: u32,
    pub max_blob_bytes: u64,
    pub max_input_bytes: u32,
    pub max_open_gates: u32,
    pub max_signal_subscriptions: u32,
    pub max_incident_emissions: u64,
    pub max_transitions: u64,
    pub max_journal_bytes_total: u64,
    pub max_value_store_entries: u64,
    pub max_cost_units: u64,
}

impl WholeWorkflowBudget {
    pub const MAX_STEPS_EXECUTABLE: u32 = 32_768;

    /// A plan that validation accepts can finish under its own cap: the cap follows the
    /// steps the plan may need once they pass `MAX_STEPS_EXECUTABLE`.
    pub(super) fn step_cap(max_total_steps: u64) -> Result<u32, BudgetTraversalError> {
        u32::try_from(max_total_steps)
            .map(|steps| steps.max(Self::MAX_STEPS_EXECUTABLE))
            .map_err(|_| BudgetTraversalError::StepCountOverflow {
                actual: max_total_steps,
            })
    }

    pub fn compute(
        nodes: &[crate::workflow::CompiledNode],
        entry: StepIdx,
        contract: &ResourceContract,
    ) -> Result<Self, WorkflowError> {
        Self::compute_budget_local(nodes, entry, contract).map_err(WorkflowError::from)
    }

    pub(crate) fn compute_budget_local(
        nodes: &[crate::workflow::CompiledNode],
        entry: StepIdx,
        contract: &ResourceContract,
    ) -> Result<Self, BudgetTraversalError> {
        let node_count = nodes.len();
        if !super::graph_domain::in_range(entry.as_usize(), node_count) {
            return Err(BudgetTraversalError::EntryOutOfBounds { entry });
        }

        if concurrent::contains_new_nodes(nodes.iter()) {
            return concurrent::compute(nodes, entry, contract);
        }

        if let Some(graph) = SmallLinearGraph::new(nodes) {
            return graph.compute(entry, contract);
        }

        {
            let mut visited: Vec<bool> = vec![false; node_count];
            let mut in_path: Vec<u16> = bounded_tracking_vec(node_count);
            let max_total_steps = count_total_steps(nodes, entry, node_count)?;
            check_total_steps_representable(max_total_steps)?;

            let mut max_fanout: u16 = 0;
            let mut max_action_tickets: u32 = 0;
            let mut max_gather_pages: u32 = 0;
            let mut max_gather_items: u32 = 0;
            let mut max_for_each_iterations: u32 = 0;
            let mut max_together_branches: u16 = 0;
            let mut max_repeat_attempts: u16 = 0;
            let mut max_timer_entries: u32 = 0;
            let mut max_open_gates: u32 = 0;
            let mut max_signal_subscriptions: u32 = 0;
            compute_reachable_metrics(
                nodes,
                entry,
                &mut visited,
                &mut in_path,
                node_count,
                &mut max_fanout,
                &mut max_action_tickets,
                &mut max_gather_pages,
                &mut max_gather_items,
                &mut max_for_each_iterations,
                &mut max_together_branches,
                &mut max_repeat_attempts,
                &mut max_timer_entries,
                &mut max_open_gates,
                &mut max_signal_subscriptions,
            )?;

            if concurrent::has_composed_gather_limits(nodes) {
                let (pages, items) = concurrent::composed_gather_limits(nodes, entry)?;
                max_gather_pages = pages;
                max_gather_items = items;
            }

            let peak = super::parallel::compute_peak(nodes.iter().enumerate().filter_map(
                |(index, node)| (visited.get(index).copied() == Some(true)).then_some(node),
            ))?;
            let max_parallel_in_flight = u16::try_from(peak)
                .map_err(|_| BudgetTraversalError::StepCountOverflow { actual: peak })?;
            let max_nesting_depth = compute_structural_depth(nodes, &visited)?;
            let (max_total_slots, max_run_time_seconds) = finalize::limits(contract.max_slots);

            let once = initial_action_limits(max_action_tickets, contract)?;
            let actions = super::action_passes::limits(nodes, entry, contract, once);
            let derived = charged_dimensions(max_total_steps, actions, contract)?;

            Ok(Self {
                max_total_steps,
                max_total_slots,
                max_fanout,
                max_nesting_depth,
                max_steps_executable: Self::step_cap(max_total_steps)?,
                max_action_tickets: actions.tickets,
                max_parallel_in_flight,
                max_retries_per_action: contract.max_retry_attempts,
                max_gather_pages,
                max_gather_items,
                max_for_each_iterations,
                max_together_branches,
                max_repeat_attempts,
                max_run_time_seconds,
                max_result_bytes: contract.max_output_bytes,
                max_total_slots_written: u32::from(contract.max_slots),
                max_timer_entries,
                max_trace_events: derived.max_trace_events,
                max_journal_batch_bytes: contract.max_journal_batch_bytes,
                max_queue_depth: contract.max_queue_depth,
                max_ipc_payload_bytes: contract.max_ipc_payload_bytes,
                max_blob_bytes: contract.max_blob_bytes,
                max_input_bytes: contract.max_input_bytes,
                max_open_gates,
                max_signal_subscriptions,
                max_incident_emissions: derived.max_incident_emissions,
                max_transitions: derived.max_transitions,
                max_journal_bytes_total: derived.max_journal_bytes_total,
                max_value_store_entries: derived.max_value_store_entries,
                max_cost_units: actions.cost,
            })
        }
    }
}

fn check_total_steps_representable(total: u64) -> Result<(), BudgetTraversalError> {
    if !super::budget_bounds::within(total, u64::from(u32::MAX)) {
        return Err(BudgetTraversalError::StepCountOverflow { actual: total });
    }
    Ok(())
}

pub(super) struct DerivedBudgetDimensions {
    pub(super) max_transitions: u64,
    pub(super) max_trace_events: u64,
    pub(super) max_journal_bytes_total: u64,
    pub(super) max_value_store_entries: u64,
    pub(super) max_incident_emissions: u64,
    pub(super) max_cost_units: u64,
}

fn initial_action_limits(
    tickets: u32,
    contract: &ResourceContract,
) -> Result<ActionLimits, BudgetTraversalError> {
    let factor = super::retry_envelope::factor(contract.max_retry_attempts);
    let cost = u64::from(tickets)
        .checked_mul(factor)
        .ok_or(BudgetTraversalError::StepCountOverflow { actual: u64::MAX })?;
    Ok(ActionLimits { tickets, cost })
}

pub(super) fn derive_budget_dimensions(
    max_total_steps: u64,
    max_action_tickets: u32,
    contract: &ResourceContract,
) -> Result<DerivedBudgetDimensions, BudgetTraversalError> {
    let actions = initial_action_limits(max_action_tickets, contract)?;
    charged_dimensions(max_total_steps, actions, contract)
}

fn charged_dimensions(
    max_total_steps: u64,
    actions: ActionLimits,
    contract: &ResourceContract,
) -> Result<DerivedBudgetDimensions, BudgetTraversalError> {
    let retry_factor = super::retry_envelope::factor(contract.max_retry_attempts);
    let max_transitions = max_total_steps
        .checked_mul(retry_factor)
        .ok_or(BudgetTraversalError::StepCountOverflow { actual: u64::MAX })?;
    let (max_trace_events, max_journal_bytes_total) = super::retry_envelope::mixed(
        max_total_steps,
        actions.tickets,
        actions.cost,
        contract.max_journal_batch_bytes,
    )
    .ok_or(BudgetTraversalError::StepCountOverflow { actual: u64::MAX })?;
    let max_value_store_entries = max_total_steps
        .checked_add(u64::from(contract.max_slots))
        .and_then(|value| value.checked_add(u64::from(contract.max_constants)))
        .ok_or(BudgetTraversalError::StepCountOverflow { actual: u64::MAX })?;
    Ok(DerivedBudgetDimensions {
        max_transitions,
        max_trace_events,
        max_journal_bytes_total,
        max_value_store_entries,
        max_incident_emissions: max_total_steps,
        max_cost_units: actions.cost,
    })
}

pub(super) fn concurrent_peak(
    nodes: &[&crate::workflow::CompiledNode],
) -> Result<Option<u64>, BudgetTraversalError> {
    if !concurrent::contains_new_nodes(nodes.iter().copied()) {
        return Ok(None);
    }
    let graph: Vec<_> = nodes.iter().map(|node| (*node).clone()).collect();
    concurrent::peak(&graph).map(Some)
}
