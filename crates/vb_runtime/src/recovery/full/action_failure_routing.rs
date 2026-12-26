#![forbid(unsafe_code)]

use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow};
use vb_core::{ActionId, SlotIdx, SlotValue, StepIdx, Taint};
use vb_storage::recovery::{
    RecoveredSlotEntry, RecoveredStepState, RecoveryError, RecoveryFrameSeed, RecoveryResult,
};
use vb_storage::{EventSeq, JournalEvent};

use crate::shard::helpers::find_error_handler_for_failure;

mod prefix;
use prefix::FailedActionPrefix;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HandlerRoute {
    pub(crate) handler: StepIdx,
    pub(crate) handler_body: Option<StepIdx>,
    pub(crate) error_slot: Option<SlotIdx>,
}

pub(crate) fn handler_route_for_failure(
    workflow: &CompiledWorkflow,
    failed: StepIdx,
) -> Option<HandlerRoute> {
    let (handler, error_slot) = find_error_handler_for_failure(workflow, failed)?;
    let handler_body = match workflow.node(handler)?.kind {
        CompiledNodeKind::ErrorHandler { body, .. } => Some(body),
        _ => None,
    };
    Some(HandlerRoute {
        handler,
        handler_body,
        error_slot,
    })
}

pub(crate) fn restore_routed_action_failure(
    seed: &mut RecoveryFrameSeed,
    events: &[JournalEvent],
    workflow: &CompiledWorkflow,
) -> RecoveryResult<bool> {
    let Some(failure) = FailedActionPrefix::parse(events) else {
        return Ok(false);
    };
    let step = failure.step;
    let Some(route) = restorable_route(seed, workflow, step, failure.action) else {
        return Ok(false);
    };
    let Some(pc) = failure.handler_pc(workflow, route, seed.pc)? else {
        return Ok(false);
    };
    mark_failed(seed, step);
    seed.pc = pc;
    if let Some(slot) = route.error_slot {
        record_error_slot(seed, slot, step);
    }
    Ok(true)
}

fn is_handler_ask_prefix(tail: &[JournalEvent], route: HandlerRoute) -> bool {
    let Some((JournalEvent::AskScheduledEvent { step, seq, .. }, preceding)) = tail.split_last()
    else {
        return false;
    };
    (*step == route.handler || Some(*step) == route.handler_body)
        && preceding.iter().all(|row| match row {
            JournalEvent::StepStarted { step, .. } => {
                *step == route.handler || Some(*step) == route.handler_body
            }
            JournalEvent::StepSucceeded { step, .. } => {
                route.handler_body.is_some() && *step == route.handler
            }
            JournalEvent::SuspensionDeadlineEvent {
                step: timed,
                schedule_seq,
                ..
            } => timed == step && *schedule_seq == *seq,
            _ => false,
        })
}

fn restorable_route(
    seed: &RecoveryFrameSeed,
    workflow: &CompiledWorkflow,
    failed: StepIdx,
    action: ActionId,
) -> Option<HandlerRoute> {
    if !matches!(
        recovered_step_state(seed, failed),
        Some(RecoveredStepState::Running | RecoveredStepState::Failed)
    ) || !matches!(workflow.node(failed)?.kind, CompiledNodeKind::Do { action: expected, .. } if expected == action)
    {
        return None;
    }
    handler_route_for_failure(workflow, failed)
}

fn started_handler_pc(
    workflow: &CompiledWorkflow,
    route: HandlerRoute,
    failed_at: EventSeq,
    tail: &[JournalEvent],
    attempt: u16,
) -> Option<StepIdx> {
    let (first, rest) = tail.split_first()?;
    let step = checked_start(first, route.handler, attempt)?;
    if !adjacent(failed_at, first.seq()) {
        return None;
    }
    if route.handler_body.is_some() {
        return wrapper_body_pc(workflow, route, first.seq(), rest, attempt);
    }
    ask_or_start_pc(workflow, step, first.seq(), rest)
}

fn wrapper_body_pc(
    workflow: &CompiledWorkflow,
    route: HandlerRoute,
    started_at: EventSeq,
    tail: &[JournalEvent],
    attempt: u16,
) -> Option<StepIdx> {
    let body = route.handler_body?;
    let Some((first, rest)) = tail.split_first() else {
        return Some(route.handler);
    };
    let output = workflow
        .node(route.handler)?
        .output
        .slot()
        .unwrap_or(SlotIdx::ZERO);
    let wrapper_succeeded = matches!(first, JournalEvent::StepSucceeded { step, output: actual, .. }
        if *step == route.handler && *actual == output);
    if wrapper_succeeded {
        if !adjacent(started_at, first.seq()) {
            return None;
        }
        if rest.is_empty() {
            return Some(body);
        }
        return started_handler_body_pc(workflow, body, first.seq(), rest, attempt);
    }
    started_handler_body_pc(workflow, body, started_at, tail, attempt)
}

fn started_handler_body_pc(
    workflow: &CompiledWorkflow,
    body: StepIdx,
    previous: EventSeq,
    events: &[JournalEvent],
    attempt: u16,
) -> Option<StepIdx> {
    let (start, tail) = events.split_first()?;
    if !adjacent(previous, start.seq()) {
        return None;
    }
    checked_start(start, body, attempt)?;
    ask_or_start_pc(workflow, body, start.seq(), tail)
}

fn ask_or_start_pc(
    workflow: &CompiledWorkflow,
    step: StepIdx,
    started_at: EventSeq,
    tail: &[JournalEvent],
) -> Option<StepIdx> {
    let (started_at, tail) = after_deadline(step, started_at, tail);
    match tail {
        [] => Some(step),
        // Ask rows use their own attempt field, not the run attempt on StepStarted.
        [
            JournalEvent::AskScheduledEvent {
                step: scheduled,
                attempt: 1,
                seq,
                ..
            },
        ] if *scheduled == step
            && adjacent(started_at, *seq)
            && matches!(workflow.node(step)?.kind, CompiledNodeKind::Ask { .. }) =>
        {
            Some(step)
        }
        _ => None,
    }
}

/// Skips the deadline row that goes before the schedule of a timed ask.
fn after_deadline(
    step: StepIdx,
    started_at: EventSeq,
    tail: &[JournalEvent],
) -> (EventSeq, &[JournalEvent]) {
    match tail.split_first() {
        Some((
            JournalEvent::SuspensionDeadlineEvent {
                step: timed, seq, ..
            },
            rest,
        )) if *timed == step && adjacent(started_at, *seq) => (*seq, rest),
        _ => (started_at, tail),
    }
}

fn checked_start(event: &JournalEvent, step: StepIdx, attempt: u16) -> Option<StepIdx> {
    matches!(event, JournalEvent::StepStarted { step: started, attempt: actual, .. }
        if *started == step && *actual == attempt)
    .then_some(step)
}

fn adjacent(before: EventSeq, after: EventSeq) -> bool {
    before.get().checked_add(1) == Some(after.get())
}

fn recovered_step_state(seed: &RecoveryFrameSeed, step: StepIdx) -> Option<RecoveredStepState> {
    seed.steps
        .iter()
        .find(|entry| entry.step == step)
        .map(|entry| entry.state)
}

fn mark_failed(seed: &mut RecoveryFrameSeed, step: StepIdx) {
    if let Some(entry) = seed.steps.iter_mut().find(|entry| entry.step == step) {
        entry.state = RecoveredStepState::Failed;
    }
}

fn record_error_slot(seed: &mut RecoveryFrameSeed, slot: SlotIdx, step: StepIdx) {
    let entry = RecoveredSlotEntry {
        slot,
        value: SlotValue::I64(i64::from(step.get())),
        taint: Taint::Clean,
    };
    match seed.slots.iter_mut().find(|existing| existing.slot == slot) {
        Some(existing) => *existing = entry,
        None => seed.slots.push(entry),
    }
}
