const CALLS: [&str; 2] = ["reschedule_kernel::schedules", "reschedule_kernel::carries_on"];

#[path = "crates/vb_runtime/src/runtime/retry_recovery/validation.rs"]
mod validation {
fn failed_ticket_schedule(
    events: &[JournalEvent],
    index: usize,
    ticket: vb_core::ActionTicket,
) -> RuntimeResult<&JournalEvent> {
    let prefix = events
        .get(..index.saturating_sub(1))
        .ok_or_else(|| invalid("failure prefix"))?;
    prefix
        .iter()
        .rev()
        .find(|event| reschedule_kernel::schedules(scheduled_step(event), ticket.step.get()))
        .ok_or_else(|| invalid("missing failed ticket schedule"))
}

fn scheduled_step(event: &JournalEvent) -> Option<u16> {
    match event {
        JournalEvent::ActionScheduledTicket { ticket, .. } => Some(ticket.step.get()),
        _ => None,
    }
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
