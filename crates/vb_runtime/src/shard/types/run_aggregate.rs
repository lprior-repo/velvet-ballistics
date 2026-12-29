pub(crate) struct RunAggregate {
    runtime_states: IndexMap<RunId, RuntimeState>,
    checked_out_runs: IndexSet<RunId>,
    terminal_runs: IndexSet<RunId>,
    pending_timer_wheel: crate::shard::fixed_timers::AdmittedTimers,
    pending_actions: IndexMap<RunId, ActionTicket>,
    // A volatile timer can be rearmed at the same instant, even after cancel
    // and reuse of a run ID. Keep one floor per shard across run cleanup.
    retired_generation: u64,
    generation_limit: u64,
    manual_generations: IndexMap<RunId, u64>,
}

impl RunAggregate {
    #[cfg(kani)]
    pub(crate) fn new() -> Self {
        Self::with_timers(crate::shard::fixed_timers::AdmittedTimers::empty())
    }

    pub(crate) fn try_with_timer_capacity(capacity: usize) -> RuntimeResult<Self> {
        Ok(Self::with_timers(
            crate::shard::fixed_timers::AdmittedTimers::try_new(capacity)?,
        ))
    }

    fn with_timers(timers: crate::shard::fixed_timers::AdmittedTimers) -> Self {
        Self {
            runtime_states: IndexMap::new(),
            checked_out_runs: IndexSet::new(),
            terminal_runs: IndexSet::new(),
            pending_timer_wheel: timers,
            pending_actions: IndexMap::new(),
            retired_generation: 0,
            generation_limit: u64::MAX,
            manual_generations: IndexMap::new(),
        }
    }

    pub(crate) fn reserve_runtime_state_slot(
        &mut self,
        run: RunId,
        capacity: usize,
    ) -> RuntimeResult<()> {
        if self.runtime_states.contains_key(&run) {
            return Ok(());
        }
        if !crate::shard::run_table::has_room(self.runtime_states.len(), capacity) {
            return Err(crate::RuntimeError::ActiveRunCapacityExceeded { capacity });
        }
        self.runtime_states
            .try_reserve(1)
            .map_err(|_| crate::RuntimeError::ActiveRunCapacityExceeded { capacity })
    }

    pub(crate) fn runtime_state_get(&self, run: RunId) -> Option<RuntimeState> {
        self.runtime_states.get(&run).copied()
    }

    pub(crate) fn runtime_state_insert(
        &mut self,
        runs: &IndexMap<RunId, RunState>,
        run: RunId,
        state: RuntimeState,
        capacity: usize,
    ) -> RuntimeResult<Option<RuntimeState>> {
        use aggregate_admission::Rejected;
        aggregate_admission::runtime_write(
            state,
            || self.terminal_contains(run),
            || runs.contains_key(&run) || self.checked_out_contains(run),
        )
        .map_err(|reason| match reason {
            Rejected::Failed => crate::RuntimeError::UnsupportedOperation {
                operation: "runtime_state_failed_terminal_split",
            },
            Rejected::Terminal => crate::RuntimeError::RunAlreadyExists,
            Rejected::Missing => crate::RuntimeError::RunNotFound,
        })?;
        self.reserve_runtime_state_slot(run, capacity)?;
        Ok(self.runtime_states.insert(run, state))
    }

    pub(crate) fn runtime_state_remove(&mut self, run: RunId) {
        let _removed = self.runtime_states.swap_remove(&run);
    }

    pub(crate) fn runtime_state_terminal_clear(&mut self, run: RunId) {
        self.runtime_state_remove(run);
    }

    pub(crate) fn checked_out_len(&self) -> usize {
        self.checked_out_runs.len()
    }

    pub(crate) fn checked_out_contains(&self, run: RunId) -> bool {
        self.checked_out_runs.contains(&run)
    }

    pub(crate) fn checked_out_iter(&self) -> impl Iterator<Item = &RunId> {
        self.checked_out_runs.iter()
    }

    pub(crate) fn reserve_checked_out_slot(
        &mut self,
        run: RunId,
        capacity: usize,
    ) -> RuntimeResult<()> {
        if self.checked_out_contains(run) {
            return Ok(());
        }
        if !crate::shard::run_table::has_room(self.checked_out_runs.len(), capacity) {
            return Err(crate::RuntimeError::ActiveRunCapacityExceeded { capacity });
        }
        self.checked_out_runs
            .try_reserve(1)
            .map_err(|_| crate::RuntimeError::ActiveRunCapacityExceeded { capacity })
    }

    pub(crate) fn checked_out_insert(&mut self, run: RunId, capacity: usize) -> RuntimeResult<()> {
        self.reserve_checked_out_slot(run, capacity)?;
        if self.checked_out_runs.insert(run) {
            Ok(())
        } else {
            Err(crate::RuntimeError::RunAlreadyExists)
        }
    }

    pub(crate) fn checked_out_remove(&mut self, run: RunId) {
        let _removed = self.checked_out_runs.swap_remove(&run);
    }
}
