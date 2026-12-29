#![forbid(unsafe_code)]

use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow};
use vb_core::{ActionId, SlotIdx, SlotValue, StepIdx, Taint};
use vb_storage::recovery::complete_scalar::keeps_position;
use vb_storage::recovery::{
    RecoveredSlotEntry, RecoveredStepState, RecoveryError, RecoveryFrameSeed, RecoveryResult,
};
use vb_storage::{EventSeq, JournalEvent};

use crate::shard::helpers::find_error_handler_for_failure;

mod handled;
#[cfg(test)]
mod handler_prefix_tests;
mod handler_reach;
mod prefix;
mod recovery_handler_prefix;
#[cfg(test)]
mod tests;
pub(crate) use handled::mark_handled_failures;
use handler_reach::{Route, Row, Stage};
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
    let handler = route.handler.get();
    let body = route.handler_body.map(StepIdx::get);
    recovery_handler_prefix::on_route(handler, body, step.get())
        && preceding.iter().all(|row| {
            use recovery_handler_prefix::BeforeAsk;
            let evidence = match row {
                JournalEvent::StepStarted { step, .. } => BeforeAsk::Started(step.get()),
                JournalEvent::StepSucceeded { step, .. } => BeforeAsk::Succeeded(step.get()),
                JournalEvent::SuspensionDeadlineEvent {
                    step, schedule_seq, ..
                } => BeforeAsk::Deadline(step.get(), schedule_seq.get()),
                row => BeforeAsk::Other(keeps_position(row)),
            };
            recovery_handler_prefix::precedes_ask(handler, body, step.get(), seq.get(), evidence)
        })
}

fn restorable_route(
    seed: &RecoveryFrameSeed,
    workflow: &CompiledWorkflow,
    failed: StepIdx,
    action: ActionId,
) -> Option<HandlerRoute> {
    let state = recovered_step_state(seed, failed);
    let expected = match workflow.node(failed)?.kind {
        CompiledNodeKind::Do { action, .. } => Some(action.get()),
        _ => None,
    };
    if !recovery_handler_prefix::restorable(
        state == Some(RecoveredStepState::Running),
        state == Some(RecoveredStepState::Failed),
        expected,
        action.get(),
    ) {
        return None;
    }
    handler_route_for_failure(workflow, failed)
}

/// The step of the handler that the run goes on with, read from the rows
/// behind the failure. `stands_there`: the frame still points at the failure.
fn started_handler_pc(
    workflow: &CompiledWorkflow,
    route: HandlerRoute,
    failed_at: EventSeq,
    tail: &[JournalEvent],
    attempt: Option<u16>,
    stands_there: bool,
) -> Option<StepIdx> {
    let steps = Route {
        handler: route.handler.get(),
        work: route.handler_body.unwrap_or(route.handler).get(),
    };
    let (mut stage, mut last) = (Stage::Failed, failed_at.get());
    for event in tail {
        let seq = event.seq().get();
        if !handler_reach::adjacent(last, seq) {
            return None;
        }
        stage = handler_reach::next_stage(steps, stage, handler_row(workflow, event, attempt))?;
        last = seq;
    }
    handler_reach::goes_on_with(steps, stage, stands_there).map(StepIdx::new)
}

fn handler_row(workflow: &CompiledWorkflow, event: &JournalEvent, attempt: Option<u16>) -> Row {
    match event {
        JournalEvent::StepStarted {
            step, attempt: at, ..
        } => Row::Started {
            step: step.get(),
            fits: attempt == Some(*at),
        },
        JournalEvent::StepSucceeded { step, output, .. } => Row::Succeeded {
            step: step.get(),
            fits: workflow
                .node(*step)
                .is_some_and(|node| node.output.slot().unwrap_or(SlotIdx::ZERO) == *output),
        },
        // Ask rows use their own attempt field, not the run attempt on StepStarted.
        JournalEvent::AskScheduledEvent { step, attempt, .. } => Row::Asked {
            step: step.get(),
            fits: *attempt == 1 && is_ask(workflow, *step),
        },
        JournalEvent::SuspensionDeadlineEvent { step, .. } => Row::Timed { step: step.get() },
        event if keeps_position(event) => Row::Aside,
        _ => Row::Other,
    }
}

fn is_ask(workflow: &CompiledWorkflow, step: StepIdx) -> bool {
    workflow
        .node(step)
        .is_some_and(|node| matches!(node.kind, CompiledNodeKind::Ask { .. }))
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
