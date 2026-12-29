impl Shard {
    /// Caps the tick's evidence rows by the journal's batch room, less the trailer rows, and returns the unit budget
    /// that cannot write past that cap. A unit adds at most `ROWS_PER_UNIT` rows, so
    /// `units * ROWS_PER_UNIT <= limit` holds for every unit, lane units included.
    fn cap_tick_rows(
        &self,
        evidence: &mut EvidenceCollector,
        step_budget_per_tick: u64,
    ) -> RuntimeEngineResult<u64> {
        use crate::engine::drive::loop_step::tick_rows::{
            ROWS_PER_UNIT, TRAILER_ROWS, tick_row_limit, units_within,
        };
        let capacity = evidence.capacity();
        self.require_tick_capacity(capacity)?;
        // An unreadable room is treated as unknown; the batch append then reports the real error.
        let room = self
            .journal
            .batch_room()
            .ok()
            .flatten()
            .unwrap_or(usize::MAX);
        let limit = tick_row_limit(capacity, room, TRAILER_ROWS);
        evidence.limit_tick_rows(limit);
        let units = units_within(limit, ROWS_PER_UNIT);
        Ok(u64::try_from(units).map_or(step_budget_per_tick, |units| {
            step_budget_per_tick.min(units)
        }))
    }

    fn require_tick_capacity(&self, capacity: usize) -> RuntimeEngineResult<()> {
        use crate::engine::drive::loop_step::tick_rows::{
            ROWS_PER_UNIT, TRAILER_ROWS, tick_row_limit,
        };
        let journal_capacity = self.journal.batch_capacity().unwrap_or(usize::MAX);
        let static_limit = tick_row_limit(capacity, journal_capacity, TRAILER_ROWS);
        if static_limit < ROWS_PER_UNIT {
            return Err(crate::engine::types::RuntimeEngineError::Core(
                vb_core::engine::EngineError::EvidenceCapacityExceeded {
                    step: vb_core::ids::StepIdx::ZERO,
                    slot: vb_core::ids::SlotIdx::ZERO,
                    capacity: static_limit,
                    len: 0,
                    required: "one drive unit of evidence rows",
                },
            ));
        }
        Ok(())
    }

    fn drive_state(
        &self,
        run: RunId,
        state: &mut RunState,
        step_budget_per_tick: u64,
        evidence: &mut EvidenceCollector,
    ) -> RuntimeEngineResult<RuntimeSignal> {
        let step_budget_per_tick = self.cap_tick_rows(evidence, step_budget_per_tick)?;
        if let Some(ticket) = self.matching_pending_action(run, state, evidence) {
            let _budget = Self::transition_tick_budget(state, step_budget_per_tick)?;
            let signal = RuntimeSignal::AwaitingAction(ticket);
            Self::check_drive_signal_budgets(state, self.open_gate_count(run), &signal)?;
            return Ok(signal);
        }
        let signal = Self::drive_state_with_manual_gates(
            state,
            step_budget_per_tick,
            self.open_gate_count(run),
            evidence,
        )?;
        self.check_issued_actions(state, &signal)?;
        Ok(signal)
    }

    fn matching_pending_action(
        &self,
        run: RunId,
        state: &RunState,
        evidence: &EvidenceCollector,
    ) -> Option<ActionTicket> {
        let ticket = self.pending_action_get(run)?;
        (evidence.is_empty()
            && state.frame.pc() == ticket.step
            && ticket.run == state.frame.run_id()
            && crate::shard::helpers::validate_action_completion(state, ticket).is_ok()
            && self.require_current_fencing_token(ticket).is_ok())
        .then_some(ticket)
    }

    fn drive_state_with_manual_gates(
        state: &mut RunState,
        step_budget_per_tick: u64,
        manual_open_gates: u64,
        evidence: &mut EvidenceCollector,
    ) -> RuntimeEngineResult<RuntimeSignal> {
        let mut budget = Self::transition_tick_budget(state, step_budget_per_tick)?;
        let signal = Self::drive_with_granted_capabilities(state, &mut budget, evidence)?;
        Self::check_drive_signal_budgets(state, manual_open_gates, &signal)?;
        Ok(signal)
    }

    fn drive_with_granted_capabilities(
        state: &mut RunState,
        budget: &mut vb_core::StepBudget,
        evidence: &mut EvidenceCollector,
    ) -> RuntimeEngineResult<RuntimeSignal> {
        let empty_caps = CapabilitySet::empty();
        let granted = state
            .admission
            .as_ref()
            .map(|admission| admission.granted_capabilities())
            .unwrap_or(&empty_caps);
        drive_deterministic_full(
            &state.workflow,
            &mut state.frame,
            budget,
            &mut state.store,
            &state.action_contracts,
            RetryPolicy::NEVER,
            evidence,
            &mut state.collect_states,
            granted,
            state.run_attempt.get(),
        )
    }

    fn check_drive_signal_budgets(
        state: &mut RunState,
        manual_open_gates: u64,
        signal: &RuntimeSignal,
    ) -> RuntimeEngineResult<()> {
        Self::check_run_time_budget(state)?;
        Self::check_suspension_budgets(state, manual_open_gates)?;
        Self::check_value_store_budget(state)?;
        Self::check_cost_budget(state, signal)?;
        Self::check_action_ticket_budget(state, signal)?;
        Self::check_retry_budget(state, signal)?;
        Self::check_incident_budget(state)?;
        Self::check_timer_entry_budget(state)?;
        Self::check_parallel_in_flight_budget(state)?;
        Self::check_total_slots_written_budget(state)?;
        Self::check_steps_executable_budget(state)?;
        Self::check_result_bytes_budget(state, signal)?;
        Self::check_gather_pages_budget(state)?;
        Self::check_gather_items_budget(state)?;
        Ok(())
    }

    fn check_gather_items_budget(state: &RunState) -> RuntimeEngineResult<()> {
        let Some(admission) = state.admission.as_ref() else {
            return Ok(());
        };
        let Some(budget) = admission.budget() else {
            return Ok(());
        };
        require_within(
            "gather_items",
            state.collect_states.total_items_consumed(),
            u64::from(budget.max_gather_items),
        )
    }

    fn apply_drive_result(
        &mut self,
        run: RunId,
        state: RunState,
        result: RuntimeEngineResult<RuntimeSignal>,
        evidence: &mut EvidenceCollector,
    ) -> Result<(), DriveApplyFailure> {
        match result {
            Ok(RuntimeSignal::Continue | RuntimeSignal::StepBudgetExhausted) => {
                self.apply_drive_continue(run, state, evidence)?;
                Ok(())
            }
            Ok(RuntimeSignal::Finished(_)) => self.apply_terminal_finished(run, state, evidence),
            Ok(RuntimeSignal::AwaitingAction(ticket)) => {
                self.apply_drive_action(run, state, ticket, evidence)
            }
            Ok(RuntimeSignal::AwaitingWait) => {
                self.apply_awaiting_timer(run, state, PendingTimerKind::Wait, evidence)
            }
            Ok(RuntimeSignal::AwaitingAsk) => {
                self.apply_awaiting_timer(run, state, PendingTimerKind::Ask, evidence)
            }
            Ok(RuntimeSignal::UnknownEngineSignal { .. }) => {
                self.apply_terminal_failed(run, state, evidence)
            }
            Err(_) => self.apply_terminal_failed(run, state, evidence),
        }
    }

    fn apply_drive_action(
        &mut self,
        run: RunId,
        state: RunState,
        ticket: ActionTicket,
        evidence: &mut EvidenceCollector,
    ) -> Result<(), DriveApplyFailure> {
        match self.keep_duplicate_action(run, state, ticket, evidence)? {
            None => Ok(()),
            Some(state) if self.refuses_call(&state, ticket) => {
                self.apply_terminal_failed(run, state, evidence)
            }
            Some(state) => self.apply_awaiting_action(run, state, ticket, evidence),
        }
    }

    fn apply_drive_continue(
        &mut self,
        run: RunId,
        mut state: RunState,
        evidence: &mut EvidenceCollector,
    ) -> Result<(), DriveApplyFailure> {
        let (journal_events, trace_events) = self
            .prepare_evidence_events(run, state.run_attempt.get(), evidence)
            .map_err(DriveApplyFailure::BeforeCommit)?;
        if !self
            .charge_drive_journal_bytes(&mut state, &journal_events)
            .map_err(DriveApplyFailure::BeforeCommit)?
        {
            return self.fail_run_on_journal_budget(run, state, trace_events);
        }
        self.append_journal_event_batch(&journal_events)
            .map_err(DriveApplyFailure::BeforeCommit)?;
        self.push_trace_events(trace_events);
        self.keep_run(run, state)
            .map_err(DriveApplyFailure::AfterCommit)?;
        self.apply(run, RuntimeEvent::DriveContinue)
            .map_err(DriveApplyFailure::AfterCommit)
    }

    /// Whether the step allows no such attempt. That is a property of the run, which then fails.
    fn refuses_call(&self, state: &RunState, ticket: ActionTicket) -> bool {
        let goes_on = self.fencing_tokens.goes_on(&ticket);
        crate::shard::helpers::scheduled_ticket(state, ticket, goes_on).is_err()
    }

    fn keep_duplicate_action(
        &mut self,
        run: RunId,
        state: RunState,
        ticket: ActionTicket,
        evidence: &EvidenceCollector,
    ) -> Result<Option<RunState>, DriveApplyFailure> {
        if !evidence.is_empty() || self.pending_action_get(run) != Some(ticket) {
            return Ok(Some(state));
        }
        self.keep_run(run, state)
            .map_err(DriveApplyFailure::AfterCommit)?;
        self.apply(run, RuntimeEvent::AwaitAction)
            .map_err(DriveApplyFailure::AfterCommit)?;
        Ok(None)
    }
}
