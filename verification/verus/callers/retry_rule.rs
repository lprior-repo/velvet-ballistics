const CALLS: [&str; 5] = ["retry_rule::rule_of", "retry_rule::allows_retry", "retry_rule::start", "retry_rule::raised", "retry_rule::may_wait"];

#[path = "crates/vb_runtime/src/shard/helpers/retry.rs"]
mod retry {

pub fn retry_metadata_exists(state: &crate::shard::types::RunState, step: StepIdx) -> bool {
    state
        .workflow
        .node(step)
        .is_some_and(|node| retry_rule::allows_retry(rule_of_step(state, node)))
}

fn rule_of_step(
    state: &crate::shard::types::RunState,
    node: &vb_core::workflow::CompiledNode,
) -> Rule {
    let next = node.routing.next.step();
    let followed_by_check = matches!(
        next.and_then(|next| state.workflow.node(next)).map(|node| &node.kind),
        Some(CompiledNodeKind::RetryCheck { .. })
    );
    retry_rule::rule_of(node.retry.is_some(), followed_by_check)
}

pub fn retry_policy_after_action(
    state: &crate::shard::types::RunState,
    step: StepIdx,
) -> RuntimeResult<RetryPolicy> {
    let Some(node) = state.workflow.node(step) else {
        return Err(RuntimeError::InvalidActionCompletion);
    };
    match (
        rule_of_step(state, node),
        node.retry,
        node.routing.next.step(),
    ) {
        (Rule::Own, Some(policy), _) => Ok(RetryPolicy {
            max_attempts: policy.max_attempts,
            base_delay_ms: policy.delay_ms,
            exponential_backoff: false,
        }),
        (Rule::Check, _, Some(next)) => Ok(RetryPolicy {
            max_attempts: retry_check_max_attempts(state, next)?,
            base_delay_ms: 0,
            exponential_backoff: false,
        }),
        _ => Err(RuntimeError::UnsupportedOperation {
            operation: "retry_metadata_missing",
        }),
    }
}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_001/ticket.rs"]
mod ticket {
impl Shard {
    pub fn ticket_with_retry_capacity(
        &self,
        ticket: ActionTicket,
        retry_policy: VbCoreRetryPolicy,
    ) -> RuntimeResult<ActionTicket> {
        let Some(state) = self.run_state_get(ticket.run) else {
            return Err(RuntimeError::RunNotFound);
        };
        if retry_policy != VbCoreRetryPolicy::Retryable
            || !crate::shard::helpers::retry_metadata_exists(state, ticket.step)
        {
            return Ok(ticket);
        }
        let policy = crate::shard::helpers::retry_policy_after_action(state, ticket.step)?;
        Ok(ActionTicket {
            capacity: crate::shard::helpers::retry_rule::raised(
                ticket.capacity,
                policy.max_attempts,
            ),
            ..ticket
        })
    }
}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_001/immediate_retry.rs"]
mod immediate_retry {
impl Shard {
    fn explicit_immediate_retry(
        &self,
        run: RunId,
        preflight: &ActionFailurePreflight,
    ) -> RuntimeResult<bool> {
        let state = self.run_state_get(run).ok_or(RuntimeError::RunNotFound)?;
        let own_rule = state
            .workflow
            .node(preflight.ticket.step)
            .is_some_and(|node| node.retry.is_some());
        Ok(retry_start(preflight, own_rule) == Start::Now)
    }
}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/retry_delay.rs"]
mod retry_delay {
impl Shard {
    fn prepare_retry_timer(
        &mut self,
        run: RunId,
        preflight: &ActionFailurePreflight,
    ) -> RuntimeResult<Option<RetryTimerPlan>> {
        // Whose rule it is does not matter to a retry that waits.
        if retry_start(preflight, true) != Start::AfterWait {
            return Ok(None);
        }
        let state = self.run_state_get(run).ok_or(RuntimeError::RunNotFound)?;
        Self::validate_retry_timer_budget(state)?;
        let generation = self
            .journal_sequence_for(run)
            .get()
            .checked_add(1)
            .ok_or(RuntimeError::InvalidTimerFire)?;
        let mut timer = PendingTimer {
            step: preflight.ticket.step,
            kind: PendingTimerKind::Wait,
            generation,
            deadline: Self::retry_timer_deadline(preflight.delay_ms)?,
        };
        let event = self.retry_timer_event(run, preflight, timer)?;
        // Keep the journal sequence in the record for every journal backend.
        // A volatile delivery also has to survive local reuse of this run ID.
        timer.generation = self.scheduled_timer_generation(run, 0)?;
        timer.deadline = Self::scheduled_retry_deadline(&event)?;
        self.prepare_pending_timer(run, timer)?;
        Ok(Some(RetryTimerPlan { timer, event }))
    }

    fn validate_retry_timer_budget(state: &RunState) -> RuntimeResult<()> {
        let max_timers = state
            .admission
            .as_ref()
            .and_then(|admission| admission.budget())
            .map(|budget| budget.max_timer_entries);
        crate::shard::helpers::retry_rule::may_wait(max_timers)
            .then_some(())
            .ok_or(RuntimeError::UnsupportedOperation {
                operation: "retry_timer_budget",
            })
    }
}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_003_chunks/chunk_002_failure_preflight.rs"]
mod chunk_002_failure_preflight {

fn retry_start(preflight: &ActionFailurePreflight, own_rule: bool) -> Start {
    crate::shard::helpers::retry_rule::start(
        preflight.outcome == ActionFailureOutcome::RetryNow,
        preflight.delay_ms,
        own_rule,
    )
}
}
