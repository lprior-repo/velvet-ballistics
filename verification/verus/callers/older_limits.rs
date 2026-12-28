const CALLS: [&str; 2] = ["older_limits::actions", "older_limits::steps"];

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
