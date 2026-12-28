const CALLS: [&str; 3] = ["run_limits::within", "run_limits::retries_within", "run_limits::steps_for_tick"];

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_005_drive_apply/drive_budgets.rs"]
mod drive_budgets {
fn require_within(budget: &'static str, used: u64, limit: u64) -> RuntimeEngineResult<()> {
    if crate::shard::run_limits::within(used, limit) {
        Ok(())
    } else {
        Err(budget_exceeded(budget, limit))
    }
}

fn require_retries_within(attempt: u16, retries: u16) -> RuntimeEngineResult<()> {
    if crate::shard::run_limits::retries_within(attempt, retries) {
        Ok(())
    } else {
        Err(budget_exceeded("retries_per_action", u64::from(retries)))
    }
}

}

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_005_drive_apply/drive_budgets.rs"]
mod drive_budgets {
impl Shard {
    fn check_result_bytes_budget(
        state: &RunState,
        signal: &RuntimeSignal,
    ) -> RuntimeEngineResult<()> {
        let RuntimeSignal::Finished(value) = signal else {
            return Ok(());
        };
        let Some(admission) = state.admission.as_ref() else {
            return Ok(());
        };
        let Some(budget) = admission.budget() else {
            return Ok(());
        };
        let size = state
            .store
            .deep_size(value)
            .map_err(crate::engine::types::RuntimeEngineError::Core)?;
        require_within("result_bytes", size, u64::from(budget.max_result_bytes))
    }

    fn check_suspension_budgets(
        state: &RunState,
        manual_open_gates: u64,
    ) -> RuntimeEngineResult<()> {
        let Some(budget) = state
            .admission
            .as_ref()
            .and_then(|admission| admission.budget())
        else {
            return Ok(());
        };
        let (ask_gates, signal_subscriptions) = suspension_counts(state);
        require_within(
            "open_gates",
            ask_gates.saturating_add(manual_open_gates),
            u64::from(budget.max_open_gates),
        )?;
        require_within(
            "signal_subscriptions",
            signal_subscriptions,
            u64::from(budget.max_signal_subscriptions),
        )
    }

    fn check_value_store_budget(state: &RunState) -> RuntimeEngineResult<()> {
        require_within(
            "value_store_bytes",
            state.store.used_bytes(),
            crate::shard::value_reservation::reserved_bytes(&state.workflow),
        )?;
        let Some(budget) = state
            .admission
            .as_ref()
            .and_then(|admission| admission.budget())
        else {
            return Ok(());
        };
        require_within(
            "value_store_entries",
            state.store.total_arena_count(),
            budget.max_value_store_entries,
        )
    }

    fn transition_tick_budget(
        state: &RunState,
        step_budget_per_tick: u64,
    ) -> RuntimeEngineResult<vb_core::engine::StepBudget> {
        let tick = vb_core::engine::StepBudget::new(step_budget_per_tick);
        let Some(budget) = state
            .admission
            .as_ref()
            .and_then(|admission| admission.budget())
        else {
            return Ok(tick);
        };
        let limit = budget.max_transitions;
        crate::shard::run_limits::steps_for_tick(
            limit,
            state.frame.executed(),
            step_budget_per_tick,
        )
        .map(vb_core::engine::StepBudget::new)
        .ok_or_else(|| budget_exceeded("transitions", limit))
    }

    fn check_cost_budget(state: &RunState, signal: &RuntimeSignal) -> RuntimeEngineResult<()> {
        let Some(budget) = state
            .admission
            .as_ref()
            .and_then(|admission| admission.budget())
        else {
            return Ok(());
        };
        require_within(
            "cost_units",
            issued_action_cost(state, signal),
            budget.max_cost_units,
        )
    }

    fn check_action_ticket_budget(
        state: &RunState,
        signal: &RuntimeSignal,
    ) -> RuntimeEngineResult<()> {
        let Some(budget) = state
            .admission
            .as_ref()
            .and_then(|admission| admission.budget())
        else {
            return Ok(());
        };
        require_within(
            "action_tickets",
            distinct_action_tickets(state, signal),
            u64::from(budget.max_action_tickets),
        )
    }

}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_005_drive_apply/drive_budgets_counts.rs"]
mod drive_budgets_counts {
impl Shard {
    fn check_retry_budget(state: &RunState, signal: &RuntimeSignal) -> RuntimeEngineResult<()> {
        let Some(admission) = state.admission.as_ref() else {
            return Ok(());
        };
        let Some(budget) = admission.budget() else {
            return Ok(());
        };
        let limit = budget.max_retries_per_action;
        for attempts in state.action_attempts.iter() {
            require_retries_within(*attempts, limit)?;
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
}

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_005_drive_apply.rs"]
mod chunk_005_drive_apply {
impl Shard {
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
}
}
