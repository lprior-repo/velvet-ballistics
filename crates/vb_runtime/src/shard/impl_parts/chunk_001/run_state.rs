impl Shard {
    pub(crate) fn reinject_pending_action(
        &mut self,
        run: RunId,
        ticket: vb_core::action::ActionTicket,
    ) -> RuntimeResult<()> {
        self.fencing_tokens.restore(run, ticket.fencing_token);
        self.fencing_tokens.count_issue(&ticket);
        self.pending_action_insert(run, ticket)?;
        Ok(())
    }

    pub(crate) fn add_executed_step_delta(&mut self, run: RunId, executed: u64) {
        let previous = self
            .accounted_executed_steps
            .get(&run)
            .copied()
            .map_or(0, |value| value);
        let Some(delta) = executed.checked_sub(previous) else {
            return;
        };
        if delta == 0 {
            return;
        }
        self.counters.add_steps(delta);
        self.accounted_executed_steps.insert(run, executed);
    }

    pub(crate) fn clear_executed_step_accounting(&mut self, run: RunId) {
        self.accounted_executed_steps.swap_remove(&run);
    }

    #[must_use]
    pub fn pending_timer_count(&self) -> usize {
        self.run_aggregate.pending_timer_len()
    }

    #[must_use]
    pub fn run_state_get(&self, run_id: RunId) -> Option<&RunState> {
        self.runs.get(&run_id)
    }

    #[must_use]
    pub fn run_state_get_mut(&mut self, run_id: RunId) -> Option<&mut RunState> {
        self.runs.get_mut(&run_id)
    }

    pub(crate) fn active_runs_iter(&self) -> impl Iterator<Item = (&RunId, &RunState)> {
        self.runs.iter()
    }

    #[must_use]
    pub fn run_state_contains(&self, run_id: RunId) -> bool {
        self.runs.contains_key(&run_id)
    }

    pub(crate) fn run_state_remove(&mut self, run_id: RunId) -> Option<RunState> {
        let state = self.runs.swap_remove(&run_id)?;
        if !self.checked_out_run_contains(run_id) {
            self.runtime_state_remove(run_id);
            let _removed_timer = self.pending_timer_remove(run_id);
            let _removed_action = self.pending_action_remove(run_id);
            let _removed_ask_authority = self.pending_ask_authorities.swap_remove(&run_id);
        }
        Some(state)
    }

    pub(crate) fn action_abi_digest_for_run_action(
        &self,
        run: RunId,
        action: ActionId,
    ) -> RuntimeResult<WorkflowDigest> {
        let state = self.run_state_get(run).ok_or(RuntimeError::RunNotFound)?;
        let contract = state
            .action_contracts
            .iter()
            .find(|c| c.id == action)
            .ok_or(RuntimeError::UnsupportedOperation {
                operation: "action_contract_not_found",
            })?;
        crate::recovery::action_contract_abi_digest(contract)
    }

    #[must_use]
    pub fn runtime_state_get(&self, run_id: RunId) -> Option<RuntimeState> {
        self.run_aggregate.runtime_state_get(run_id)
    }

    pub(crate) fn runtime_state_insert(
        &mut self,
        run_id: RunId,
        state: RuntimeState,
    ) -> RuntimeResult<Option<RuntimeState>> {
        self.run_aggregate
            .runtime_state_insert(&self.runs, run_id, state, self.max_active_runs)
    }

    pub(crate) fn runtime_state_remove(&mut self, run_id: RunId) {
        if self.run_state_contains(run_id) || self.checked_out_run_contains(run_id) {
            return;
        }
        self.run_aggregate.runtime_state_remove(run_id);
    }

    pub(crate) fn runtime_state_terminal_clear(&mut self, run_id: RunId) {
        self.run_aggregate.runtime_state_terminal_clear(run_id);
    }

    #[must_use]
    pub fn terminal_runs_contains(&self, run_id: RunId) -> bool {
        self.run_aggregate.terminal_contains(run_id)
    }
}
