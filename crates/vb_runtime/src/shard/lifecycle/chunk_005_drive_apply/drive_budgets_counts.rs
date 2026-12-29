impl Shard {
    fn check_retry_budget(state: &RunState, signal: &RuntimeSignal) -> RuntimeEngineResult<()> {
        let Some(admission) = state.admission.as_ref() else {
            return Ok(());
        };
        let Some(budget) = admission.budget() else {
            return Ok(());
        };
        let limit = budget.max_retries_per_action;
        for (step, attempts) in state.action_attempts.iter().enumerate() {
            let redrive_reset = state.run_attempt.get() > 1
                && *attempts == 1
                && state
                    .frame
                    .step_state(vb_core::ids::StepIdx::new(u16::try_from(step).unwrap_or(u16::MAX)))
                    == Ok(vb_core::frame::StepState::Running);
            if !redrive_reset {
                require_retries_within(*attempts, limit)?;
            }
        }
        if let RuntimeSignal::AwaitingAction(ticket) = signal {
            require_retries_within(ticket.attempt, limit)?;
        }
        Ok(())
    }

    fn check_incident_budget(state: &RunState) -> RuntimeEngineResult<()> {
        let Some(admission) = state.admission.as_ref() else {
            return Ok(());
        };
        let Some(budget) = admission.budget() else {
            return Ok(());
        };
        require_within(
            "incident_emissions",
            state.frame.executed(),
            budget.max_incident_emissions,
        )
    }

    fn check_timer_entry_budget(state: &RunState) -> RuntimeEngineResult<()> {
        let Some(admission) = state.admission.as_ref() else {
            return Ok(());
        };
        let Some(budget) = admission.budget() else {
            return Ok(());
        };
        let mut timer_entries: u64 = 0;
        for index in 0..state.frame.step_count() {
            let step = vb_core::ids::StepIdx::new(index);
            if matches!(
                state.frame.step_state(step),
                Ok(vb_core::frame::StepState::Waiting) | Ok(vb_core::frame::StepState::Asking)
            ) {
                timer_entries = timer_entries.saturating_add(1);
            }
        }
        require_within(
            "timer_entries",
            timer_entries,
            u64::from(budget.max_timer_entries),
        )
    }

    fn check_parallel_in_flight_budget(state: &RunState) -> RuntimeEngineResult<()> {
        let Some(admission) = state.admission.as_ref() else {
            return Ok(());
        };
        let Some(budget) = admission.budget() else {
            return Ok(());
        };
        let in_flight = u64::from(state.frame.parallel_in_flight());
        require_within(
            "parallel_in_flight",
            in_flight,
            u64::from(budget.max_parallel_in_flight),
        )
    }

    fn check_total_slots_written_budget(state: &RunState) -> RuntimeEngineResult<()> {
        let Some(admission) = state.admission.as_ref() else {
            return Ok(());
        };
        let Some(budget) = admission.budget() else {
            return Ok(());
        };
        let written = state.frame.written_slot_count();
        require_within(
            "total_slots_written",
            written,
            u64::from(budget.max_total_slots_written),
        )
    }

    fn check_steps_executable_budget(state: &RunState) -> RuntimeEngineResult<()> {
        let Some(admission) = state.admission.as_ref() else {
            return Ok(());
        };
        let Some(budget) = admission.budget() else {
            return Ok(());
        };
        let executed = state.frame.executed();
        let limit = u64::from(budget.max_steps_executable);
        require_within("steps_executable", executed, limit).or_else(|refused| {
            let raised = with_loop_tickets(state, budget).max_steps_executable;
            if crate::shard::run_limits::within(executed, u64::from(raised)) {
                Ok(())
            } else {
                Err(refused)
            }
        })
    }

    fn check_gather_pages_budget(state: &RunState) -> RuntimeEngineResult<()> {
        let Some(admission) = state.admission.as_ref() else {
            return Ok(());
        };
        let Some(budget) = admission.budget() else {
            return Ok(());
        };
        require_within(
            "gather_pages",
            state.collect_states.total_pages_delivered(),
            u64::from(budget.max_gather_pages),
        )
    }
}
