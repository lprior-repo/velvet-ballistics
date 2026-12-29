const CALLS: [&str; 1] = ["timer_policy::permitted"];

#[path = "crates/vb_runtime/src/runtime/retry_recovery/validation/timer_checks.rs"]
mod timer_checks {
    pub(super) fn validate_checkpoint_schedule(
        checkpoint: &RunCheckpointV1,
        run: RunId,
        schedule: (vb_storage::EventSeq, vb_core::StepIdx, u16),
        timer: &RetryTimerV1,
        workflow: &CompiledWorkflow,
    ) -> RuntimeResult<()> {
        let (seq, step, attempt) = schedule;
        let ticket = timer.failed_ticket;
        let node = workflow.node(step).ok_or_else(|| invalid("step missing"))?;
        let policy = node.retry.ok_or_else(|| invalid("policy missing"))?;
        validate_checkpoint_ticket_fields(checkpoint, run, (seq, step, attempt), ticket, timer)?;
        let planned = match node.kind {
            vb_core::CompiledNodeKind::Do { action, .. } => Some(action.get()),
            _ => None,
        };
        validate_timer_policy(timer, seq.get(), policy, planned)
    }

    fn validate_timer_policy(
        timer: &RetryTimerV1,
        seq: u64,
        policy: vb_core::workflow::CompiledRetryPolicy,
        planned: Option<u16>,
    ) -> RuntimeResult<()> {
        let ticket = timer.failed_ticket;
        let timing = timer_policy::Schedule {
            capacity: ticket.capacity,
            next: timer.next_attempt,
            start: timer.scheduled_unix_ms,
            deadline: timer.deadline_unix_ms,
            generation: timer.generation,
            action: ticket.action.get(),
        };
        if !timer_policy::permitted(timing, policy.max_attempts, policy.delay_ms, seq, planned) {
            return Err(invalid("checkpoint/failure/policy identity mismatch"));
        }
        Ok(())
    }
}
