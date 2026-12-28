use super::reschedule_kernel::{self, Authority};
use super::tail_kernel::{self, Phase, TailRow};
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(in crate::runtime::retry_recovery) struct ScheduledRetryAction {
    pub(in crate::runtime::retry_recovery) ticket: vb_core::ActionTicket,
    pub(in crate::runtime::retry_recovery) seq: vb_storage::EventSeq,
    pub(in crate::runtime::retry_recovery) input: vb_core::SlotIdx,
    pub(in crate::runtime::retry_recovery) output: vb_core::SlotIdx,
    pub(in crate::runtime::retry_recovery) action_abi_digest: vb_core::WorkflowDigest,
}

struct RetryTailProgress {
    charge: u64,
    last_seq: u64,
    phase: Phase,
}

pub(super) fn scheduled_retry_action(
    tail: &[JournalEvent],
    failed: vb_core::ActionTicket,
) -> RuntimeResult<Option<ScheduledRetryAction>> {
    let Some(action) = tail.last().and_then(scheduled_action) else {
        return Ok(None);
    };
    if action.ticket.step != failed.step {
        return Ok(None);
    }
    if tail.len() != 3 {
        return Err(invalid("rescheduled action tail length"));
    }
    Ok(Some(action))
}

pub(in crate::runtime::retry_recovery) fn scheduled_action(
    event: &JournalEvent,
) -> Option<ScheduledRetryAction> {
    let JournalEvent::ActionScheduledTicket {
        ticket,
        seq,
        input,
        output,
        action_abi_digest,
        ..
    } = event
    else {
        return None;
    };
    Some(ScheduledRetryAction {
        ticket: *ticket,
        seq: *seq,
        input: *input,
        output: *output,
        action_abi_digest: *action_abi_digest,
    })
}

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

pub(super) fn validate_rescheduled_action(
    action: &ScheduledRetryAction,
    workflow: &CompiledWorkflow,
    contracts: &[vb_core::action::ActionContract],
) -> RuntimeResult<()> {
    let next = action.ticket;
    let contract = contracts
        .get(usize::from(next.action.get()))
        .filter(|contract| contract.id == next.action)
        .ok_or_else(|| invalid("next action contract"))?;
    let node = workflow
        .node(next.step)
        .ok_or_else(|| invalid("next action node"))?;
    if action.action_abi_digest != crate::recovery::action_contract_abi_digest(contract)?
        || node.output.slot() != Some(action.output)
        || !matches!(node.kind, vb_core::CompiledNodeKind::Do { input: expected, .. } if expected == action.input)
    {
        return Err(invalid("rescheduled action ABI mismatch"));
    }
    Ok(())
}

fn retry_tail_charge(event: &JournalEvent) -> RuntimeResult<u64> {
    match event {
        JournalEvent::StepStarted { .. }
        | JournalEvent::WaitResolvedEvent { .. }
        | JournalEvent::ActionScheduledTicket { .. } => crate::journal::storage_event_bytes(event),
        _ => Err(invalid("unsupported tail charge")),
    }
}
