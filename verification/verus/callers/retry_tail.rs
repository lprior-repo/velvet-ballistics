const CALLS: [&str; 3] = ["tail_kernel::after", "tail_kernel::may_run", "tail_kernel::is_next"];

#[path = "crates/vb_runtime/src/runtime/retry_recovery/validation/retry_tail.rs"]
mod retry_tail {
pub(super) fn validate_retry_tail(
    tail: &[JournalEvent],
    failed: vb_core::ActionTicket,
    next: vb_core::ActionTicket,
    generation: u64,
) -> RuntimeResult<u64> {
    let mut progress = RetryTailProgress {
        charge: 0,
        last_seq: generation,
        phase: Phase::TimerSet,
    };
    for event in tail {
        validate_retry_tail_event(&mut progress, event, failed, next)?;
    }
    if !tail_kernel::may_run(progress.phase)
        || next.run != failed.run
        || next.action != failed.action
        || next.run_attempt != failed.run_attempt
        || !vb_core::action::action_ticket_has_valid_key(next)
    {
        return Err(invalid("rescheduled action authority mismatch"));
    }
    Ok(progress.charge)
}

fn validate_retry_tail_event(
    progress: &mut RetryTailProgress,
    event: &JournalEvent,
    failed: vb_core::ActionTicket,
    next: vb_core::ActionTicket,
) -> RuntimeResult<()> {
    let seq = event.seq().get();
    if event.run_id() != failed.run || !tail_kernel::is_next(progress.last_seq, seq) {
        return Err(invalid("tail sequence/run mismatch"));
    }
    progress.last_seq = seq;
    progress.charge = progress
        .charge
        .checked_add(retry_tail_charge(event)?)
        .ok_or_else(|| invalid("tail charge overflow"))?;
    progress.phase = tail_kernel::after(progress.phase, tail_row(event, failed, next))
        .ok_or_else(|| invalid("rescheduled action tail is inconsistent"))?;
    Ok(())
}

fn tail_row(
    event: &JournalEvent,
    failed: vb_core::ActionTicket,
    next: vb_core::ActionTicket,
) -> TailRow {
    let of_failed = |step, attempt| step == failed.step && attempt == failed.run_attempt;
    match event {
        JournalEvent::StepStarted { step, attempt, .. } if of_failed(*step, *attempt) => {
            TailRow::StepStarted
        }
        JournalEvent::WaitResolvedEvent { step, attempt, .. } if of_failed(*step, *attempt) => {
            TailRow::WaitResolved
        }
        JournalEvent::ActionScheduledTicket { ticket, .. } if *ticket == next => {
            TailRow::ActionScheduled
        }
        _ => TailRow::Foreign,
    }
}

}
