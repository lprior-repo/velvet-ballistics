const CALLS: [&str; 2] = ["graph_domain::compose_gathers", "graph_domain::in_range"];

#[path = "crates/vb_core/src/budget/compute.rs"]
mod compute {
impl WholeWorkflowBudget {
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

            let once = ActionLimits {
                tickets: max_action_tickets,
                cost: u64::from(max_action_tickets)
                    * super::retry_envelope::factor(contract.max_retry_attempts),
            };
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

pub(super) fn concurrent_peak(
    nodes: &[&crate::workflow::CompiledNode],
) -> Result<Option<u64>, BudgetTraversalError> {
    if !concurrent::contains_new_nodes(nodes.iter().copied()) {
        return Ok(None);
    }
    let graph: Vec<_> = nodes.iter().map(|node| (*node).clone()).collect();
    concurrent::peak(&graph).map(Some)
}
}

#[path = "crates/vb_core/src/budget/concurrent/mod.rs"]
mod concurrent {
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
}
