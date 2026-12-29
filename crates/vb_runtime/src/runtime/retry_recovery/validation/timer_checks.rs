use super::*;

#[path = "adjacent_failure.rs"]
mod adjacent_failure;
#[cfg(test)]
#[path = "timer_guard_tests.rs"]
mod timer_guard_tests;
#[path = "timer_policy.rs"]
mod timer_policy;
#[path = "timer_position.rs"]
mod timer_position;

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

fn validate_checkpoint_ticket_fields(
    checkpoint: &RunCheckpointV1,
    run: RunId,
    schedule: (vb_storage::EventSeq, vb_core::StepIdx, u16),
    ticket: vb_core::ActionTicket,
    timer: &RetryTimerV1,
) -> RuntimeResult<()> {
    let (seq, step, attempt) = schedule;
    let image = (
        checkpoint.run_id.get(),
        checkpoint.retry_step.get(),
        checkpoint.run_attempt.get(),
    );
    if !timer_position::bound(
        image,
        (ticket.run.get(), ticket.step.get(), ticket.run_attempt),
        (run.get(), step.get(), attempt),
        checkpoint.prior_seq,
        seq.get(),
        checkpoint.action_attempts.get(step.as_usize()).copied(),
        timer.next_attempt,
    ) {
        return Err(invalid("checkpoint/failure/policy identity mismatch"));
    }
    Ok(())
}

pub(super) fn validate_failure_adjacency(
    failure: Option<FailureRow>,
    ticket: vb_core::ActionTicket,
) -> RuntimeResult<()> {
    let previous =
        failure.map(|row| (row.run.get(), row.step.get(), row.action.get(), row.attempt));
    let expected = (
        ticket.run.get(),
        ticket.step.get(),
        ticket.action.get(),
        ticket.attempt,
    );
    if !adjacent_failure::exact(previous, expected) {
        return Err(invalid("timer is not adjacent to the exact action failure"));
    }
    Ok(())
}
