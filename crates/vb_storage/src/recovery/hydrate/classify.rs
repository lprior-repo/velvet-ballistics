#![forbid(unsafe_code)]

pub(super) mod recovery_hydration_refusal;

#[cfg(test)]
mod refusal_tests;

use std::collections::BTreeSet;

use crate::JournalEvent;
use crate::recovery::types::{
    RecoveryCannotResumeState, RecoveryError, RecoveryResult, RunSnapshot,
};
use vb_core::{RunId, StepIdx};

pub(crate) fn reject_if_cannot_resume(
    snapshot: &RunSnapshot,
    tail_events: &[JournalEvent],
    run_id: RunId,
) -> RecoveryResult<()> {
    let cannot_resume = classify_snapshot_tail_cannot_resume(snapshot, tail_events);
    recovery_hydration_refusal::check_resume(run_id, cannot_resume).map_err(|(run, state)| {
        RecoveryError::UnsupportedFrameSeed {
            run,
            reason: String::from(state.unsupported_reason()),
        }
    })
}

#[must_use]
pub fn classify_snapshot_tail_cannot_resume(
    _snapshot: &RunSnapshot,
    tail_events: &[JournalEvent],
) -> RecoveryCannotResumeState {
    let mut state = RecoveryCannotResumeState::RESUMABLE;
    let mut pending_waits: BTreeSet<StepIdx> = BTreeSet::new();
    let mut pending_asks: BTreeSet<StepIdx> = BTreeSet::new();
    let mut pending_actions: BTreeSet<StepIdx> = BTreeSet::new();
    for event in tail_events {
        mark_slot_value_none(&mut state, event);
        drain_classify_event_to_pending_sets(
            &mut pending_waits,
            &mut pending_asks,
            &mut pending_actions,
            event,
        );
    }
    set_cannot_resume_from_pending_sets(
        &mut state,
        &pending_waits,
        &pending_asks,
        &pending_actions,
    );
    state
}

fn mark_slot_value_none(state: &mut RecoveryCannotResumeState, event: &JournalEvent) {
    if let JournalEvent::SlotWrittenEvent { value: None, .. } = event {
        state.slot_values = true;
    }
}

fn drain_classify_event_to_pending_sets(
    pending_waits: &mut BTreeSet<StepIdx>,
    pending_asks: &mut BTreeSet<StepIdx>,
    pending_actions: &mut BTreeSet<StepIdx>,
    event: &JournalEvent,
) {
    match event {
        JournalEvent::RetryTimerScheduled { step, .. }
        | JournalEvent::WaitScheduledEvent { step, .. } => {
            pending_waits.insert(*step);
        }
        JournalEvent::WaitResolvedEvent { step, .. } => {
            pending_waits.remove(step);
        }
        JournalEvent::AskScheduledEvent { step, .. } => {
            pending_asks.insert(*step);
        }
        JournalEvent::AskAnsweredEvent { step, .. } => {
            pending_asks.remove(step);
        }
        JournalEvent::AskTimedOutEvent { step, .. } => {
            pending_asks.remove(step);
        }
        JournalEvent::ActionScheduled { step, .. } => {
            pending_actions.insert(*step);
        }
        JournalEvent::ActionCompletedEvent { step, .. } => {
            pending_actions.remove(step);
        }
        JournalEvent::ActionFailedEvent { step, .. } => {
            pending_actions.remove(step);
        }
        JournalEvent::ActionScheduledTicket { ticket, .. } => {
            pending_actions.insert(ticket.step);
        }
        JournalEvent::ActionCompletedEnvelope { ticket, .. } => {
            pending_actions.remove(&ticket.step);
        }
        JournalEvent::ActionAbandoned { ticket, .. } => {
            pending_actions.remove(&ticket.step);
        }
        _ => {}
    }
}

fn set_cannot_resume_from_pending_sets(
    state: &mut RecoveryCannotResumeState,
    waits: &BTreeSet<StepIdx>,
    asks: &BTreeSet<StepIdx>,
    actions: &BTreeSet<StepIdx>,
) {
    state.pending_timers = !waits.is_empty();
    state.pending_asks = !asks.is_empty();
    state.pending_actions = !actions.is_empty();
}
