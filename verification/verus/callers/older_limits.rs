const CALLS: [&str; 3] = ["older_limits::actions", "older_limits::held", "older_limits::steps"];

#[path = "crates/vb_core/src/budget/aggregate_validate.rs"]
mod aggregate_validate {
impl AggregateResourceBudget {
    fn with_loop_tickets(
        self,
        workflow: &CompiledWorkflow,
    ) -> Result<Self, AggregateBudgetError> {
        let required = Self::from_workflow(workflow)?;
        let recorded = self.action_limits();
        let actions = counted_once(workflow).map_or(recorded, |once| {
            older_limits::actions(recorded, once, required.action_limits())
        });
        Ok(Self {
            max_steps_executable: older_limits::steps(
                self.max_steps_executable,
                WholeWorkflowBudget::MAX_STEPS_EXECUTABLE,
                required.max_steps_executable,
            ),
            max_action_tickets: actions.tickets,
            max_cost_units: actions.cost,
            ..self
        })
    }
}
}

#[path = "crates/vb_core/src/budget/action_passes.rs"]
mod action_passes {
fn limits(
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
}
