impl Shard {
    /// Install a caller-selected timer. A generation jump reserves one of
    /// `max_active_runs` manual IDs until normal generations catch up. A jump
    /// to the maximum can therefore retain that slot for the shard lifetime.
    /// Callers replacing an entry must provide a fresh identity themselves.
    pub fn pending_timer_insert(
        &mut self,
        run_id: RunId,
        timer: PendingTimer,
    ) -> RuntimeResult<Option<PendingTimer>> {
        if !self
            .run_aggregate
            .run_is_live_for_boundary(&self.runs, run_id)
        {
            return Err(RuntimeError::RunNotFound);
        }
        let jump = self
            .next_pending_timer_generation(run_id)
            .is_some_and(|next| timer.generation > next);
        if jump {
            self.run_aggregate
                .reserve_manual_generation(run_id, self.max_active_runs)?;
        }
        let old = self.install_scheduled_timer(run_id, timer)?;
        if jump {
            self.run_aggregate
                .record_manual_generation(run_id, timer.generation);
        }
        Ok(old)
    }

    pub(crate) fn install_scheduled_timer(
        &mut self,
        run_id: RunId,
        timer: PendingTimer,
    ) -> RuntimeResult<Option<PendingTimer>> {
        self.run_aggregate
            .pending_timer_insert(&self.runs, self.max_active_runs, run_id, timer)
    }

    #[must_use]
    pub fn pending_timer_get(&self, run_id: RunId) -> Option<PendingTimer> {
        self.run_aggregate.pending_timer_get(run_id)
    }

    #[must_use]
    pub fn pending_timer_clone(&self) -> IndexMap<RunId, PendingTimer> {
        self.run_aggregate.pending_timer_clone()
    }

    pub fn pending_timer_remove(&mut self, run_id: RunId) -> Option<PendingTimer> {
        self.run_aggregate.pending_timer_remove(run_id)
    }

    #[must_use]
    pub fn pending_timer_contains(&self, run_id: RunId) -> bool {
        self.run_aggregate.pending_timer_contains(run_id)
    }

    pub(crate) fn pending_timer_iter(&self) -> impl Iterator<Item = (RunId, PendingTimer)> + '_ {
        self.run_aggregate.pending_timer_iter()
    }

    pub(crate) fn prepare_pending_timer(
        &mut self,
        run: RunId,
        timer: PendingTimer,
    ) -> RuntimeResult<()> {
        self.run_aggregate
            .prepare_pending_timer(run, timer, self.max_active_runs)
    }

    pub(crate) fn clear_pending_timers(&mut self) {
        self.run_aggregate.pending_timer_clear();
    }

    pub fn pending_action_insert(
        &mut self,
        run_id: RunId,
        ticket: vb_core::action::ActionTicket,
    ) -> RuntimeResult<Option<vb_core::action::ActionTicket>> {
        self.run_aggregate
            .pending_action_insert(&self.runs, self.max_active_runs, run_id, ticket)
    }

    #[must_use]
    pub fn pending_action_get(&self, run_id: RunId) -> Option<vb_core::action::ActionTicket> {
        self.run_aggregate.pending_action_get(run_id)
    }

    #[must_use]
    pub(crate) fn pending_action_len(&self) -> usize {
        self.run_aggregate.pending_action_len()
    }

    #[must_use]
    pub fn pending_action_clone(&self) -> IndexMap<RunId, vb_core::action::ActionTicket> {
        self.run_aggregate.pending_action_clone()
    }

    pub fn pending_action_remove(
        &mut self,
        run_id: RunId,
    ) -> Option<vb_core::action::ActionTicket> {
        self.run_aggregate.pending_action_remove(run_id)
    }

    pub(crate) fn pending_action_iter(
        &self,
    ) -> impl Iterator<Item = (&RunId, &vb_core::action::ActionTicket)> {
        self.run_aggregate.pending_action_iter()
    }
}
