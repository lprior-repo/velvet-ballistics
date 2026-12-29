impl RunAggregate {
    pub(crate) fn terminal_contains(&self, run: RunId) -> bool {
        self.terminal_runs.contains(&run)
    }

    pub(crate) fn terminal_insert(
        &mut self,
        runs: &IndexMap<RunId, RunState>,
        run: RunId,
        capacity: usize,
    ) -> RuntimeResult<bool> {
        if self.terminal_contains(run) {
            return Ok(false);
        }
        if runs.contains_key(&run) {
            return Err(crate::RuntimeError::RunAlreadyExists);
        }
        if !self.checked_out_contains(run) {
            return Err(crate::RuntimeError::RunNotFound);
        }
        self.reserve_terminal_slot(run, capacity)?;
        self.runtime_state_remove(run);
        self.checked_out_remove(run);
        let _removed_timer = self.pending_timer_remove(run);
        let _removed_action = self.pending_actions.swap_remove(&run);
        Ok(self.terminal_runs.insert(run))
    }

    pub(crate) fn terminal_remove(&mut self, run: RunId) {
        let _removed = self.terminal_runs.shift_remove(&run);
    }

    pub(super) fn terminal_position(&self, run: RunId) -> Option<usize> {
        self.terminal_runs.get_index_of(&run)
    }

    // Recovery holds the shard exclusively. Removing this run freed its slot;
    // putting it at the back instead would change which terminal id expires next.
    pub(super) fn restore_terminal_position(&mut self, run: RunId, position: usize) {
        let at = position.min(self.terminal_runs.len());
        let _restored = self.terminal_runs.shift_insert(at, run);
    }

    pub(crate) fn reserve_terminal_insert_slot(
        &mut self,
        run: RunId,
        capacity: usize,
    ) -> RuntimeResult<()> {
        if self.terminal_runs.contains(&run) {
            return Ok(());
        }
        if capacity == 0 {
            return Err(crate::RuntimeError::ActiveRunCapacityExceeded { capacity });
        }
        if !crate::shard::run_table::has_room(self.terminal_runs.len(), capacity) {
            return Ok(());
        }
        self.terminal_runs
            .try_reserve(1)
            .map_err(|_| crate::RuntimeError::ActiveRunCapacityExceeded { capacity })
    }

    fn reserve_terminal_slot(&mut self, run: RunId, capacity: usize) -> RuntimeResult<()> {
        if self.terminal_runs.contains(&run) {
            return Ok(());
        }
        if capacity == 0 {
            return Err(crate::RuntimeError::ActiveRunCapacityExceeded { capacity });
        }
        if !crate::shard::run_table::has_room(self.terminal_runs.len(), capacity) {
            let evicted = self.terminal_runs.iter().next().copied();
            if let Some(evicted) = evicted {
                let _removed = self.terminal_runs.shift_remove(&evicted);
            }
        }
        self.terminal_runs
            .try_reserve(1)
            .map_err(|_| crate::RuntimeError::ActiveRunCapacityExceeded { capacity })
    }

    pub(crate) fn run_is_live_for_boundary(
        &self,
        runs: &IndexMap<RunId, RunState>,
        run: RunId,
    ) -> bool {
        aggregate_admission::boundary_live(self.terminal_contains(run), || {
            runs.contains_key(&run) || self.checked_out_contains(run)
        })
    }

    pub(crate) fn pending_timer_len(&self) -> usize {
        self.pending_timer_wheel.len()
    }

    pub(crate) fn reserve_pending_timer_slot(
        &mut self,
        run: RunId,
        capacity: usize,
    ) -> RuntimeResult<()> {
        self.pending_timer_wheel.reserve(run, capacity)
    }

    pub(crate) fn pending_timer_insert(
        &mut self,
        runs: &IndexMap<RunId, RunState>,
        capacity: usize,
        run: RunId,
        timer: PendingTimer,
    ) -> RuntimeResult<Option<PendingTimer>> {
        if !self.run_is_live_for_boundary(runs, run) {
            return Err(crate::RuntimeError::RunNotFound);
        }
        self.reserve_pending_timer_slot(run, capacity)?;
        let previous = self.pending_timer_wheel.insert(run, timer, capacity)?;
        if let Some(old) = previous
            && old.generation != timer.generation
        {
            self.retire_generation(run, old.generation);
        }
        if let Some(manual) = self.manual_generations.get_mut(&run) {
            *manual = super::generation_floor::raise(*manual, timer.generation);
        }
        Ok(previous)
    }

    pub(crate) fn pending_timer_get(&self, run: RunId) -> Option<PendingTimer> {
        self.pending_timer_wheel.get(run)
    }

    pub(crate) fn pending_timer_clone(&self) -> IndexMap<RunId, PendingTimer> {
        self.pending_timer_iter().collect()
    }

    pub(crate) fn pending_timer_remove(&mut self, run: RunId) -> Option<PendingTimer> {
        let timer = self.pending_timer_wheel.remove(run)?;
        self.retire_generation(run, timer.generation);
        Some(timer)
    }

    pub(crate) fn pending_timer_contains(&self, run: RunId) -> bool {
        self.pending_timer_wheel.get(run).is_some()
    }

    pub(crate) fn pending_timer_iter(&self) -> impl Iterator<Item = (RunId, PendingTimer)> + '_ {
        self.pending_timer_wheel.iter()
    }

    pub(crate) fn pending_timer_clear(&mut self) {
        let highest = self
            .pending_timer_wheel
            .highest_generation(&self.manual_generations);
        self.retired_generation = super::generation_floor::raise(self.retired_generation, highest);
        self.pending_timer_wheel.clear();
    }

    pub(crate) fn next_timer_deadline(&self) -> Option<Instant> {
        self.pending_timer_wheel.next_deadline()
    }

    pub(crate) fn pending_timer_due_peek(
        &self,
        now: Instant,
    ) -> Option<crate::shard::timer_wheel::TimerEntry> {
        self.pending_timer_wheel.due_peek(now)
    }

    pub(crate) fn prepare_pending_timer(
        &mut self,
        run: RunId,
        timer: PendingTimer,
        capacity: usize,
    ) -> RuntimeResult<()> {
        self.reserve_pending_timer_slot(run, capacity)?;
        self.pending_timer_wheel.prepare(run, timer, capacity)
    }

    pub(crate) fn pending_action_len(&self) -> usize {
        self.pending_actions.len()
    }

    pub(crate) fn reserve_pending_action_slot(
        &mut self,
        run: RunId,
        capacity: usize,
    ) -> RuntimeResult<()> {
        if self.pending_actions.contains_key(&run) {
            return Ok(());
        }
        if !crate::shard::run_table::has_room(self.pending_actions.len(), capacity) {
            return Err(crate::RuntimeError::ActiveRunCapacityExceeded { capacity });
        }
        self.pending_actions
            .try_reserve(1)
            .map_err(|_| crate::RuntimeError::ActiveRunCapacityExceeded { capacity })
    }

    pub(crate) fn pending_action_insert(
        &mut self,
        runs: &IndexMap<RunId, RunState>,
        capacity: usize,
        run: RunId,
        ticket: ActionTicket,
    ) -> RuntimeResult<Option<ActionTicket>> {
        if !self.run_is_live_for_boundary(runs, run) {
            return Err(crate::RuntimeError::RunNotFound);
        }
        self.reserve_pending_action_slot(run, capacity)?;
        Ok(self.pending_actions.insert(run, ticket))
    }

    pub(crate) fn pending_action_get(&self, run: RunId) -> Option<ActionTicket> {
        self.pending_actions.get(&run).copied()
    }

    pub(crate) fn pending_action_clone(&self) -> IndexMap<RunId, ActionTicket> {
        self.pending_actions.clone()
    }

    pub(crate) fn pending_action_remove(&mut self, run: RunId) -> Option<ActionTicket> {
        self.pending_actions.swap_remove(&run)
    }

    pub(crate) fn pending_action_iter(&self) -> impl Iterator<Item = (&RunId, &ActionTicket)> {
        self.pending_actions.iter()
    }
}
