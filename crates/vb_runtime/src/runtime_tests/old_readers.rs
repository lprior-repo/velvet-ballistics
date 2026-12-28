// The functions that read all rows of a run at once, as they were before each became a
// reader that sees one row at a time. Kept as the second implementation that the readers
// are compared with.

use crate::RuntimeResult;
use crate::shard::Issued;
use vb_core::CompiledWorkflow;
use vb_core::ids::{RunId, StepIdx, TenantId};
use vb_storage::recovery::complete_scalar::keeps_position;
use vb_storage::{EventSeq, JournalEvent as E};

pub(super) fn action_attempts(events: &[E], step_count: u16) -> Box<[u16]> {
    let mut attempts = crate::shard::helpers::new_action_attempts(step_count);
    for event in events {
        let (step, attempt, ceiling) = match event {
            E::ActionScheduledTicket { ticket, .. } => {
                (ticket.step, ticket.attempt, ticket.attempt)
            }
            E::ActionScheduled { step, attempt, .. }
            | E::ActionCompletedEvent { step, attempt, .. }
            | E::ActionFailedEvent { step, attempt, .. } => {
                (*step, *attempt, u16::MAX)
            }
            E::ActionCompletedEnvelope { ticket, .. }
            | E::ActionAbandoned { ticket, .. } => {
                (ticket.step, ticket.attempt, u16::MAX)
            }
            _ => continue,
        };
        if let Some(slot) = attempts.get_mut(step.as_usize()) {
            *slot = attempt.max((*slot).min(ceiling));
        }
    }
    attempts
}

pub(super) fn tenant(events: &[E]) -> Option<TenantId> {
    events.iter().rev().find_map(|event| match event {
        E::TenantAdmissionEvent { tenant, .. } => Some(*tenant),
        _ => None,
    })
}

pub(super) fn journal_bytes(events: &[E]) -> RuntimeResult<u64> {
    let mut total = 0_u64;
    for event in events {
        let len = crate::journal::storage_event_bytes(event)?;
        total = total
            .checked_add(len)
            .ok_or(crate::RuntimeError::EncodeFailed)?;
    }
    Ok(total)
}

pub(super) fn highest_token(events: &[E]) -> u64 {
    let tokens = events.iter().filter_map(|event| match event {
        E::ActionScheduledTicket { ticket, .. }
        | E::ActionCompletedEnvelope { ticket, .. }
        | E::ActionAbandoned { ticket, .. } => Some(ticket.fencing_token),
        _ => None,
    });
    tokens.fold(0, u64::max)
}

pub(super) fn issued(events: &[E]) -> Issued {
    events
        .iter()
        .fold(Issued::default(), |so_far, event| match event {
            E::ActionScheduledTicket { ticket, .. } => crate::shard::issued_behind(so_far, ticket),
            _ => so_far,
        })
}

pub(super) fn current_run_attempt(events: &[E]) -> u16 {
    events
        .iter()
        .filter(|event| {
            !matches!(
                event,
                E::RetryCheckpoint { .. }
                    | E::ActionScheduled { .. }
                    | E::ActionCompletedEvent { .. }
                    | E::ActionFailedEvent { .. }
                    | E::RetryScheduledEvent { .. }
            )
        })
        .filter_map(E::attempt)
        .fold(1, u16::max)
}

pub(super) fn is_over(events: &[E]) -> bool {
    let current = current_run_attempt(events);
    if matches!(events.last(), Some(E::AskTimedOutEvent { attempt, .. }) if *attempt == current) {
        return true;
    }
    events.iter().rev().any(|event| {
        vb_storage::recovery::is_terminal_event(event) && event.attempt().unwrap_or(1) == current
    })
}

pub(super) fn sole_admission(events: &[E]) -> Option<&E> {
    let mut admissions = events
        .iter()
        .filter(|event| matches!(event, E::RunAdmission { .. } | E::RunAdmissionBudget { .. }));
    let admission = admissions.next()?;
    if admissions.next().is_some() {
        return None;
    }
    crate::recovery::admission_is_new_bound(admission).then_some(admission)
}

/// The open schedule of the wait or the question of a step.
pub(super) fn open_schedule(
    events: &[E],
    run: RunId,
    step: StepIdx,
    question: bool,
) -> Option<(EventSeq, u16)> {
    let mut open = None;
    for event in events.iter().filter(|event| event.run_id() == run) {
        match event {
            E::AskScheduledEvent {
                seq,
                step: of,
                attempt,
                ..
            } if question && *of == step => {
                open = (*attempt != 0).then_some((*seq, *attempt));
            }
            E::WaitScheduledEvent {
                seq,
                step: of,
                attempt,
                ..
            } if !question && *of == step => {
                open = (*attempt != 0).then_some((*seq, *attempt));
            }
            E::AskAnsweredEvent {
                step: of, attempt, ..
            }
            | E::AskTimedOutEvent {
                step: of, attempt, ..
            } if question && *of == step && open.is_some_and(|(_, by)| by == *attempt) => {
                open = None;
            }
            E::WaitResolvedEvent {
                step: of, attempt, ..
            } if !question && *of == step && open.is_some_and(|(_, by)| by == *attempt) => {
                open = None;
            }
            _ => {}
        }
    }
    open
}

pub(super) fn deadline(events: &[E], run: RunId, step: StepIdx, at: EventSeq) -> Option<u64> {
    events.iter().rev().find_map(|event| match event {
        E::SuspensionDeadlineEvent {
            run: owner,
            step: timed,
            schedule_seq,
            deadline_unix_ms,
            ..
        } if *owner == run && *timed == step && *schedule_seq == at => Some(*deadline_unix_ms),
        _ => None,
    })
}

/// Whether the last two rows that move the run are a failure and the start of its handler.
pub(super) fn is_routed_handler_start(events: &[E], plan: &CompiledWorkflow) -> bool {
    let mut rows = events.iter().rev().filter(|event| !keeps_position(event));
    let (Some(E::StepStarted { step, .. }), Some(E::ActionFailedEvent { step: failed, .. })) =
        (rows.next(), rows.next())
    else {
        return false;
    };
    crate::recovery::handler_route_for_failure(plan, *failed)
        .is_some_and(|route| route.handler == *step)
}

/// The rows before the failure that the latest retry timer of the run attempt waits on.
pub(super) fn latest_retry_timer(events: &[E]) -> Option<(usize, usize)> {
    if is_over(events) {
        return None;
    }
    events
        .iter()
        .enumerate()
        .rev()
        .take_while(|(_, event)| !matches!(event, E::RetryCheckpoint { .. }))
        .find(|(_, event)| matches!(event, E::RetryTimerScheduled { .. }))
        .map(|(index, _)| (index, events.len() - index - 1))
}

/// Whether the journal owes the decision about a retry at once, or a refusal of its ticket.
pub(super) fn immediate_retry(events: &[E], workflow: &CompiledWorkflow) -> RuntimeResult<()> {
    let refused = |reason: &str| crate::RuntimeError::RecoveryCannotResume {
        reason: String::from(reason),
    };
    let last = events
        .iter()
        .rposition(|event| matches!(event, E::ActionFailedEvent { .. }));
    let Some(index) = last else { return Ok(()) };
    let E::ActionFailedEvent {
        run,
        step,
        action,
        attempt,
        ..
    } = &events[index]
    else {
        return Ok(());
    };
    let policy = workflow.node(*step).and_then(|node| {
        let planned =
            matches!(node.kind, vb_core::CompiledNodeKind::Do { action: of, .. } if of == *action);
        node.retry.filter(|policy| planned && policy.delay_ms == 0)
    });
    let ticket = events[..index].iter().rev().find_map(|event| match event {
        E::ActionScheduledTicket {
            run: of, ticket, ..
        } if of == run
            && ticket.run == *run
            && (ticket.step, ticket.action, ticket.attempt) == (*step, *action, *attempt) =>
        {
            Some(*ticket)
        }
        _ => None,
    });
    let (Some(policy), Some(ticket)) = (policy, ticket) else {
        return Ok(());
    };
    if ticket.capacity != policy.max_attempts {
        return Err(refused("pending_action_capacity_mismatch"));
    }
    if !vb_core::action::retry::can_advance(ticket.attempt, policy.max_attempts) {
        return Ok(());
    }
    let mut tail = events[index + 1..]
        .iter()
        .filter(|event| !keeps_position(event));
    let decided = match tail.next() {
        Some(E::RunFailedEvent {
            run: of, attempt, ..
        }) => of == run && *attempt == ticket.run_attempt,
        Some(E::StepStarted {
            run: of,
            step: started,
            attempt,
            ..
        }) => {
            let handler = crate::recovery::handler_route_for_failure(workflow, *step);
            of == run
                && *attempt == ticket.run_attempt
                && (handler.is_some_and(|route| route.handler == *started)
                    || matches!(tail.next(), Some(E::ActionScheduledTicket { run: of, ticket: next, .. })
                        if started == step
                            && of == run
                            && (next.run, next.step, next.action, next.run_attempt)
                                == (ticket.run, ticket.step, ticket.action, ticket.run_attempt)
                            && ticket.attempt.checked_add(1) == Some(next.attempt)))
        }
        _ => false,
    };
    decided
        .then_some(())
        .ok_or_else(|| refused("immediate_retry_decision_missing"))
}
