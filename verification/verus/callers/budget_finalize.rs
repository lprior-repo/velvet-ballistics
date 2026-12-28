const CALLS: [&str; 1] = ["finalize::limits"];

#[path = "crates/vb_core/src/budget/compute.rs"]
mod compute {
impl WholeWorkflowBudget {
    pub(crate) fn try_small_budget(
        nodes: &[crate::workflow::CompiledNode],
        entry: StepIdx,
        contract: &ResourceContract,
    ) -> Result<Option<Self>, BudgetTraversalError> {
        if entry.as_usize() >= nodes.len() {
            return Err(BudgetTraversalError::EntryOutOfBounds { entry });
        }
        SmallLinearGraph::new(nodes)
            .map(|graph| graph.compute(entry, contract))
            .transpose()
    }

    pub(crate) fn compute_budget_local(
        nodes: &[crate::workflow::CompiledNode],
        entry: StepIdx,
        contract: &ResourceContract,
    ) -> Result<Self, BudgetTraversalError> {
        if let Some(budget) = Self::try_small_budget(nodes, entry, contract)? {
            return Ok(budget);
        }
        let node_count = nodes.len();
        if concurrent::contains_new_nodes(nodes) {
            return concurrent::compute(nodes, entry, contract);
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

            let derived = derive_budget_dimensions(max_total_steps, max_action_tickets, contract)?;
            let once = ActionLimits {
                tickets: max_action_tickets,
                cost: derived.max_cost_units,
            };
            let actions = super::action_passes::limits(nodes, entry, contract, once);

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
                max_trace_events: max_total_steps,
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
}

#[path = "crates/vb_core/src/budget/concurrent/output.rs"]
mod output {
fn apply_contract(b: &mut WholeWorkflowBudget, c: &ResourceContract) {
    (b.max_total_slots, b.max_run_time_seconds) = crate::budget::finalize::limits(c.max_slots);
    b.max_retries_per_action = c.max_retry_attempts;
    b.max_result_bytes = c.max_output_bytes;
    b.max_total_slots_written = u32::from(c.max_slots);
    b.max_journal_batch_bytes = c.max_journal_batch_bytes;
    b.max_queue_depth = c.max_queue_depth;
    b.max_ipc_payload_bytes = c.max_ipc_payload_bytes;
    b.max_blob_bytes = c.max_blob_bytes;
    b.max_input_bytes = c.max_input_bytes;
}

}

#[path = "crates/vb_core/src/budget/small_linear.rs"]
mod small_linear {
impl<'a> SmallLinearGraph<'a> {
    pub(super) fn compute(
        self,
        entry: StepIdx,
        contract: &ResourceContract,
    ) -> Result<WholeWorkflowBudget, BudgetTraversalError> {
        let metrics = small_linear_metrics(self.nodes, entry)?;
        let derived = derive_budget_dimensions(metrics.steps, metrics.actions, contract)?;
        let (max_total_slots, max_run_time_seconds) = finalize::limits(contract.max_slots);
        Ok(WholeWorkflowBudget {
            max_total_steps: metrics.steps,
            max_total_slots,
            max_fanout: 0,
            max_nesting_depth: 0,
            max_steps_executable: WholeWorkflowBudget::step_cap(metrics.steps)?,
            max_action_tickets: metrics.actions,
            max_parallel_in_flight: 0,
            max_retries_per_action: contract.max_retry_attempts,
            max_gather_pages: 0,
            max_gather_items: 0,
            max_for_each_iterations: 0,
            max_together_branches: 0,
            max_repeat_attempts: 0,
            max_run_time_seconds,
            max_result_bytes: contract.max_output_bytes,
            max_total_slots_written: u32::from(contract.max_slots),
            max_timer_entries: metrics.timers,
            max_trace_events: metrics.steps,
            max_journal_batch_bytes: contract.max_journal_batch_bytes,
            max_queue_depth: contract.max_queue_depth,
            max_ipc_payload_bytes: contract.max_ipc_payload_bytes,
            max_blob_bytes: contract.max_blob_bytes,
            max_input_bytes: contract.max_input_bytes,
            max_open_gates: metrics.gates,
            max_signal_subscriptions: metrics.signals,
            max_incident_emissions: derived.max_incident_emissions,
            max_transitions: derived.max_transitions,
            max_journal_bytes_total: derived.max_journal_bytes_total,
            max_value_store_entries: derived.max_value_store_entries,
            max_cost_units: derived.max_cost_units,
        })
    }

}
}
