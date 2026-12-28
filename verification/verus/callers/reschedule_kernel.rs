const CALLS: [&str; 2] = ["reschedule_kernel::schedules", "reschedule_kernel::carries_on"];

#[path = "crates/vb_runtime/src/runtime/retry_recovery/validation.rs"]
mod validation {
pub(super) fn replace_schedule(
    schedules: &mut Vec<ScheduledRetryAction>,
    next: ScheduledRetryAction,
) {
    let step = next.ticket.step.get();
    schedules.retain(|old| !reschedule_kernel::schedules(Some(old.ticket.step.get()), step));
    schedules.push(next);
}

fn failed_ticket_schedule(
    schedules: &[ScheduledRetryAction],
    ticket: vb_core::ActionTicket,
) -> RuntimeResult<&ScheduledRetryAction> {
    schedules
        .iter()
        .rev()
        .find(|event| {
            reschedule_kernel::schedules(Some(event.ticket.step.get()), ticket.step.get())
        })
        .ok_or_else(|| invalid("missing failed ticket schedule"))
}

}

#[path = "crates/vb_runtime/src/runtime/retry_recovery/validation/retry_tail.rs"]
mod retry_tail {
pub(super) fn validate_rescheduled_ticket(
    failed: vb_core::ActionTicket,
    next: vb_core::ActionTicket,
    timer: &RetryTimerV1,
) -> RuntimeResult<()> {
    if !reschedule_kernel::carries_on(authority(&failed), authority(&next), timer.next_attempt) {
        return Err(invalid("rescheduled action authority mismatch"));
    }
    Ok(())
}

fn authority(ticket: &vb_core::ActionTicket) -> Authority {
    Authority {
        attempt: ticket.attempt,
        capacity: ticket.capacity,
        key: ticket.idempotency_key,
    }
}

}

