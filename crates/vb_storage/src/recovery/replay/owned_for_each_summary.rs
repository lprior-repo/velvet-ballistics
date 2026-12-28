#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use crate::recovery::types::{
    RecoveredPendingAction, RecoveryRuntimeSummary, RecoveryTerminalState,
};
use crate::{EventSeq, JournalEvent};
use vb_core::{ActionId, StepIdx};

/// Counts the rows of a run that a replay follows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReplayedRowCounts(Option<RecoveryRuntimeSummary>);

impl ReplayedRowCounts {
    #[must_use]
    pub fn summary(&self) -> RecoveryRuntimeSummary {
        self.0
            .unwrap_or_else(|| empty(vb_core::RunId::new(0), EventSeq::ZERO))
    }

    pub fn push(&mut self, event: &JournalEvent) {
        let counts = self
            .0
            .get_or_insert_with(|| empty(event.run_id(), event.seq()));
        counts.last_seq = event.seq();
        count_step(counts, event);
        count_action(counts, event);
        count_end(counts, event);
    }
}

const fn empty(run: vb_core::RunId, seq: EventSeq) -> RecoveryRuntimeSummary {
    RecoveryRuntimeSummary {
        run,
        first_seq: seq,
        last_seq: seq,
        workflow: None,
        steps_started: 0,
        steps_succeeded: 0,
        actions_scheduled: 0,
        actions_resolved: 0,
        suspensions: 0,
        slots_written: 0,
        terminal: None,
    }
}

const fn add(count: &mut u64) {
    *count = count.saturating_add(1);
}

const fn count_step(counts: &mut RecoveryRuntimeSummary, event: &JournalEvent) {
    match event {
        JournalEvent::RunAccepted { workflow, .. } if counts.workflow.is_none() => {
            counts.workflow = Some(*workflow);
        }
        JournalEvent::StepStarted { .. } => {
            add(&mut counts.steps_started);
            counts.terminal = None;
        }
        JournalEvent::StepSucceeded { .. } => add(&mut counts.steps_succeeded),
        JournalEvent::SlotWrittenEvent { .. } => add(&mut counts.slots_written),
        JournalEvent::WaitScheduledEvent { .. }
        | JournalEvent::AskScheduledEvent { .. }
        | JournalEvent::RetryTimerScheduled { .. }
        | JournalEvent::RetryScheduledEvent { .. } => add(&mut counts.suspensions),
        _ => {}
    }
}

const fn count_action(counts: &mut RecoveryRuntimeSummary, event: &JournalEvent) {
    match event {
        JournalEvent::ActionScheduled { .. } | JournalEvent::ActionScheduledTicket { .. } => {
            add(&mut counts.actions_scheduled);
        }
        JournalEvent::ActionCompletedEvent { .. }
        | JournalEvent::ActionFailedEvent { .. }
        | JournalEvent::ActionAbandoned { .. } => add(&mut counts.actions_resolved),
        JournalEvent::ActionCompletedEnvelope { .. } => {
            add(&mut counts.actions_resolved);
            add(&mut counts.steps_succeeded);
            add(&mut counts.slots_written);
        }
        _ => {}
    }
}

const fn count_end(counts: &mut RecoveryRuntimeSummary, event: &JournalEvent) {
    counts.terminal = match event {
        JournalEvent::AskTimedOutEvent { .. } | JournalEvent::RunFailedEvent { .. } => {
            Some(RecoveryTerminalState::Failed)
        }
        JournalEvent::RunFinished { result, .. } => {
            Some(RecoveryTerminalState::Finished { result: *result })
        }
        JournalEvent::RunCancelled { .. } => Some(RecoveryTerminalState::Cancelled),
        JournalEvent::RunKilled { .. } => Some(RecoveryTerminalState::Killed),
        _ => counts.terminal,
    };
}

pub(super) fn summary(events: &[JournalEvent]) -> RecoveryRuntimeSummary {
    let mut counts = ReplayedRowCounts::default();
    for event in events {
        counts.push(event);
    }
    counts.summary()
}

/// Counts the rows of a history that replay or another proof has accepted.
#[must_use]
pub fn summarize_replayed_events(events: &[JournalEvent]) -> RecoveryRuntimeSummary {
    summary(events)
}

/// The actions that were scheduled and not resolved.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PendingActionRows(BTreeSet<(StepIdx, ActionId)>);

impl PendingActionRows {
    pub fn push(&mut self, event: &JournalEvent) {
        match event {
            JournalEvent::ActionScheduled { step, action, .. }
            | JournalEvent::ActionScheduledTicket {
                ticket: vb_core::action::ActionTicket { step, action, .. },
                ..
            } => {
                self.0.insert((*step, *action));
            }
            JournalEvent::ActionCompletedEvent { step, action, .. }
            | JournalEvent::ActionFailedEvent { step, action, .. }
            | JournalEvent::ActionCompletedEnvelope {
                ticket: vb_core::action::ActionTicket { step, action, .. },
                ..
            }
            | JournalEvent::ActionAbandoned {
                ticket: vb_core::action::ActionTicket { step, action, .. },
                ..
            } => {
                self.0.remove(&(*step, *action));
            }
            _ => {}
        }
    }

    #[must_use]
    pub fn pending(&self) -> Vec<RecoveredPendingAction> {
        self.0
            .iter()
            .map(|(step, action)| RecoveredPendingAction {
                step: *step,
                action: *action,
            })
            .collect()
    }
}

pub(super) fn pending_actions(events: &[JournalEvent]) -> Vec<RecoveredPendingAction> {
    let mut rows = PendingActionRows::default();
    for event in events {
        rows.push(event);
    }
    rows.pending()
}

pub(super) fn unsupported_replay_event(event: &JournalEvent) -> bool {
    matches!(
        event,
        JournalEvent::ActionScheduled { .. }
            | JournalEvent::AskTimedOutEvent { .. }
            | JournalEvent::ActionCompletedEvent { .. }
            | JournalEvent::ActionAbandoned { .. }
            | JournalEvent::RetryScheduledEvent { .. }
            | JournalEvent::RunCancelled { .. }
            | JournalEvent::RunKilled { .. }
    )
}
