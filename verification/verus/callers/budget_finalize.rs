const CALLS: [&str; 7] = [
    "finalize::limits",
    "retry_envelope::factor",
    "retry_envelope::limits",
    "retry_envelope::mixed",
    "derive_budget_dimensions",
    "charged_dimensions",
    "initial_action_limits",
];

#[path = "crates/vb_core/src/budget/compute.rs"]
mod compute {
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
}

#[path = "crates/vb_core/src/budget/concurrent/output.rs"]
mod output {
fn apply_derived(
    b: &mut WholeWorkflowBudget,
    m: &Metrics,
    c: &ResourceContract,
) -> Result<(), BudgetTraversalError> {
    let d = derive_budget_dimensions(m.steps, narrow(m.actions)?, c)?;
    b.max_incident_emissions = d.max_incident_emissions;
    b.max_transitions = d.max_transitions;
    b.max_trace_events = d.max_trace_events;
    b.max_journal_bytes_total = d.max_journal_bytes_total;
    b.max_value_store_entries = d.max_value_store_entries;
    b.max_cost_units = d.max_cost_units;
    Ok(())
}

pub(super) fn budget(
    m: Metrics,
    c: &ResourceContract,
) -> Result<WholeWorkflowBudget, BudgetTraversalError> {
    let mut b = EMPTY;
    apply_metrics(&mut b, &m)?;
    apply_contract(&mut b, c);
    apply_derived(&mut b, &m, c)?;
    Ok(b)
}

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
            max_trace_events: derived.max_trace_events,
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
