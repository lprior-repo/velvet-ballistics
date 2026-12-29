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

    pub(crate) fn expire_overdue_run_lifetime(&mut self) -> RuntimeResult<()> {
        // The sweep is opportunistic. Admission and per-drive checks still require time.
        let Some(now) = crate::shard::helpers::wall_clock_millis_since_epoch() else {
            if self.runs.values().any(|state| {
                state
                    .admission
                    .as_ref()
                    .and_then(crate::admission::RunAdmission::budget)
                    .is_some()
            }) {
                self.control.deferred_lifetime_scans =
                    self.control.deferred_lifetime_scans.saturating_add(1);
            }
            return Ok(());
        };
        let Some((run, limit)) = self.find_overdue_run_lifetime(now) else {
            return Ok(());
        };
        self.apply_lifetime_expiry(run, limit)
    }

    fn find_overdue_run_lifetime(&self, now: u64) -> Option<(RunId, u64)> {
        self.runs.iter().find_map(|(&run, state)| {
            let budget = state.admission.as_ref()?.budget()?;
            let Some(started) = state.run_started_millis else {
                return Some((run, budget.max_run_time_seconds));
            };
            match vb_core::budget::RunLifetimeBudget::from_budget(started, &budget) {
                Ok(lifetime) if !lifetime.is_expired(now) => None,
                _ => Some((run, budget.max_run_time_seconds)),
            }
        })
    }

    fn apply_lifetime_expiry(&mut self, run: RunId, limit: u64) -> RuntimeResult<()> {
        let state = self
            .run_state_get(run)
            .cloned()
            .ok_or(RuntimeError::RunNotFound)?;
        self.reserve_terminal_run_slot(run)?;
        self.reserve_checked_out_run_slot(run)?;
        let (failed, within_budget) =
            self.commit_run_failure_within_budget(run, &[], state.frame.pc(), &state)?;
        self.retire_failed_run(run, failed)?;
        if !within_budget {
            self.apply(run, RuntimeEvent::Fail)?;
        }
        self.control.last_lifetime_expiry = Some((run, limit));
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn last_lifetime_expiry(&self) -> Option<(RunId, u64)> {
        self.control.last_lifetime_expiry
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

    /// Counts every dispatch. The checks above see one count per step, so a loop could
    /// pass them with any number of tickets.
    fn check_issued_actions(
        &self,
        state: &RunState,
        signal: &RuntimeSignal,
    ) -> RuntimeEngineResult<()> {
        let (RuntimeSignal::AwaitingAction(ticket), Some(budget)) = (
            signal,
            state
                .admission
                .as_ref()
                .and_then(|admission| admission.budget()),
        ) else {
            return Ok(());
        };
        let issued = self.fencing_tokens.issued_with(&ActionTicket {
            attempt: ticket.attempt.max(recorded_attempt(state, ticket.step)),
            ..*ticket
        });
        if issued.tickets <= u64::from(budget.max_action_tickets)
            && issued.cost <= budget.max_cost_units
        {
            return Ok(());
        }
        let budget = with_loop_tickets(state, budget);
        require_within(
            "action_tickets",
            issued.tickets,
            ticket_limit(state, &budget),
        )?;
        require_within("cost_units", issued.cost, budget.max_cost_units)
    }
}

fn recorded_attempt(state: &RunState, step: vb_core::ids::StepIdx) -> u16 {
    state
        .action_attempts
        .get(step.as_usize())
        .copied()
        .unwrap_or_default()
}

/// A `RetryCheck` runs its body again as a new call, which the plan counts as cost only.
fn ticket_limit(state: &RunState, budget: &vb_core::AggregateResourceBudget) -> u64 {
    let repeats = (0..state.workflow.node_count())
        .filter_map(|step| state.workflow.node(vb_core::ids::StepIdx::new(step)))
        .any(|node| matches!(node.kind, vb_core::CompiledNodeKind::RetryCheck { .. }));
    if repeats {
        budget.max_cost_units
    } else {
        u64::from(budget.max_action_tickets)
    }
}

/// The limits a run admitted by an older release gets today.
fn with_loop_tickets(
    state: &RunState,
    budget: vb_core::AggregateResourceBudget,
) -> vb_core::AggregateResourceBudget {
    budget.with_loop_tickets(&state.workflow).unwrap_or(budget)
}

fn suspension_counts(state: &RunState) -> (u64, u64) {
    let mut ask_gates: u64 = 0;
    let mut signal_subscriptions: u64 = 0;
    for index in 0..state.frame.step_count() {
        let step = vb_core::ids::StepIdx::new(index);
        let Some(node) = state.workflow.node(step) else {
            continue;
        };
        ask_gates = ask_gates.saturating_add(u64::from(
            matches!(
                state.frame.step_state(step),
                Ok(vb_core::frame::StepState::Asking)
            ) && matches!(node.kind, vb_core::workflow::CompiledNodeKind::Ask { .. }),
        ));
        signal_subscriptions = signal_subscriptions.saturating_add(u64::from(
            matches!(
                state.frame.step_state(step),
                Ok(vb_core::frame::StepState::Waiting)
            ) && matches!(
                node.kind,
                vb_core::workflow::CompiledNodeKind::WaitEvent { .. }
            ),
        ));
    }
    (ask_gates, signal_subscriptions)
}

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

fn budget_exceeded(budget: &'static str, limit: u64) -> crate::engine::types::RuntimeEngineError {
    crate::engine::types::RuntimeEngineError::Core(vb_core::engine::EngineError::BudgetExceeded {
        budget,
        limit,
    })
}

fn issued_action_cost(state: &RunState, signal: &RuntimeSignal) -> u64 {
    let issued = state.action_attempts.iter().fold(0_u64, |total, attempts| {
        total.saturating_add(u64::from(*attempts))
    });
    let RuntimeSignal::AwaitingAction(ticket) = signal else {
        return issued;
    };
    let recorded = state
        .action_attempts
        .get(ticket.step.as_usize())
        .copied()
        .unwrap_or_default();
    issued
        .saturating_sub(u64::from(recorded))
        .saturating_add(u64::from(recorded.max(ticket.attempt)))
}

fn distinct_action_tickets(state: &RunState, signal: &RuntimeSignal) -> u64 {
    let distinct = state.action_attempts.iter().fold(0_u64, |total, attempts| {
        total.saturating_add(u64::from(*attempts > 0))
    });
    let RuntimeSignal::AwaitingAction(ticket) = signal else {
        return distinct;
    };
    let recorded = state
        .action_attempts
        .get(ticket.step.as_usize())
        .copied()
        .unwrap_or_default();
    distinct.saturating_add(u64::from(recorded == 0))
}
