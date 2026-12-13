#![forbid(unsafe_code)]

use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow};
use vb_core::{ActionId, SlotIdx, SlotValue, StepIdx, Taint};
use vb_storage::JournalEvent;
use vb_storage::recovery::{
    RecoveredSlotEntry, RecoveredStepState, RecoveryFrameSeed, RecoveryResult,
};

use crate::shard::helpers::find_error_handler_for_failure;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FailureEvidence {
    Unjournaled,
    Started {
        first: StepIdx,
        second: Option<StepIdx>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RoutedFailure {
    step: StepIdx,
    action: ActionId,
    evidence: FailureEvidence,
}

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
    let Some(failed) = routed_failure_evidence(events) else {
        return Ok(false);
    };
    let Some(route) = restorable_route(seed, &failed, workflow) else {
        return Ok(false);
    };
    match failed.evidence {
        FailureEvidence::Unjournaled => {
            if seed.pc == failed.step {
                restore_transition(seed, &failed, route.handler, &route);
                return Ok(true);
            }
        }
        FailureEvidence::Started { first, second } => {
            if let Some(pc) = resumed_step(first, second, &route) {
                restore_transition(seed, &failed, pc, &route);
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn restorable_route(
    seed: &RecoveryFrameSeed,
    failed: &RoutedFailure,
    workflow: &CompiledWorkflow,
) -> Option<HandlerRoute> {
    if recovered_step_state(seed, failed.step) != Some(RecoveredStepState::Running) {
        return None;
    }
    let node = workflow.node(failed.step)?;
    if !matches!(node.kind, CompiledNodeKind::Do { action, .. } if action == failed.action) {
        return None;
    }
    handler_route_for_failure(workflow, failed.step)
}

fn resumed_step(first: StepIdx, second: Option<StepIdx>, route: &HandlerRoute) -> Option<StepIdx> {
    if first != route.handler {
        return None;
    }
    match (second, route.handler_body) {
        (None, _) => Some(first),
        (Some(second), Some(inner)) if second == inner => Some(second),
        _ => None,
    }
}

fn restore_transition(
    seed: &mut RecoveryFrameSeed,
    failed: &RoutedFailure,
    pc: StepIdx,
    route: &HandlerRoute,
) {
    mark_failed(seed, failed.step);
    seed.pc = pc;
    if let Some(slot) = route.error_slot {
        record_error_slot(seed, slot, failed.step);
    }
}

fn routed_failure_evidence(events: &[JournalEvent]) -> Option<RoutedFailure> {
    let (index, step, action) = last_action_failed(events)?;
    let evidence = match events.get(index.checked_add(1)?..)? {
        [] => FailureEvidence::Unjournaled,
        [JournalEvent::StepStarted { step: first, .. }] => FailureEvidence::Started {
            first: *first,
            second: None,
        },
        [
            JournalEvent::StepStarted { step: first, .. },
            JournalEvent::StepStarted { step: second, .. },
        ] => FailureEvidence::Started {
            first: *first,
            second: Some(*second),
        },
        _ => return None,
    };
    Some(RoutedFailure {
        step,
        action,
        evidence,
    })
}

fn last_action_failed(events: &[JournalEvent]) -> Option<(usize, StepIdx, ActionId)> {
    events
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, event)| match event {
            JournalEvent::ActionFailedEvent { step, action, .. } => Some((index, *step, *action)),
            _ => None,
        })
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
