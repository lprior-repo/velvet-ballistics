#![forbid(unsafe_code)]

use vb_core::ids::{ActionId, RunId, StepIdx, WorkflowDigest};
use vb_storage::JournalEvent;

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusError {
    RunNotFound { run_id: RunId },
    Inconsistency { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DerivedStatus {
    Pending,
    Active,
    WaitingAction {
        pending_action: ActionId,
        pending_step: StepIdx,
    },
    WaitingAnswer {
        pending_step: StepIdx,
    },
    Completed,
    Failed,
    Cancelled,
    BackingOff {
        retry_step: StepIdx,
    },
    Inconsistency(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayExplainEntry {
    pub seq: u64,
    pub event_type: &'static str,
    pub workflow_digest: Option<WorkflowDigest>,
    pub record_kind: Option<vb_storage::RecordKind>,
    pub step: Option<u16>,
    pub action: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotBoundary {
    pub seq: u64,
    pub run_id: RunId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunReplayTimeline {
    pub run_id: RunId,
    pub snapshot_boundary: Option<SnapshotBoundary>,
    pub entries: Vec<ReplayExplainEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayTimeline {
    Valid { runs: Vec<RunReplayTimeline> },
    Empty,
}

#[must_use]
pub fn derive_status_from_events(events: &[JournalEvent]) -> DerivedStatus {
    if events.is_empty() {
        return DerivedStatus::Pending;
    }

    let mut pending_action: Option<ActionId> = None;
    let mut pending_step: Option<StepIdx> = None;
    let mut retry_step: Option<StepIdx> = None;
    let mut terminal_state: Option<DerivedStatus> = None;

    for event in events {
        match event {
            JournalEvent::RunCancelled { .. } => {
                terminal_state = Some(DerivedStatus::Cancelled);
            }
            JournalEvent::RunFinished { .. } => {
                terminal_state = Some(DerivedStatus::Completed);
            }
            JournalEvent::RunFailedEvent { .. } => {}
            JournalEvent::RetryScheduledEvent { step, .. } => {
                retry_step = Some(*step);
            }
            JournalEvent::ActionScheduled { action, step, .. } if pending_action.is_none() => {
                pending_action = Some(*action);
                pending_step = Some(*step);
            }
            JournalEvent::ActionScheduledTicket { ticket, .. } if pending_action.is_none() => {
                pending_action = Some(ticket.action);
                pending_step = Some(ticket.step);
            }
            JournalEvent::AskScheduledEvent { step, .. }
            | JournalEvent::WaitScheduledEvent { step, .. }
                if pending_action.is_none() && terminal_state.is_none() =>
            {
                return DerivedStatus::WaitingAnswer {
                    pending_step: *step,
                };
            }
            _ => {}
        }
    }

    if let Some(status) = terminal_state {
        if let (Some(_), DerivedStatus::Completed) = (pending_action, &status) {
            return DerivedStatus::Inconsistency(
                "stale pending action after completed run".to_string(),
            );
        }
        return status;
    }

    let has_failed = events
        .iter()
        .any(|e| matches!(e, JournalEvent::RunFailedEvent { .. }));

    if has_failed {
        if let Some(step) = retry_step {
            return DerivedStatus::BackingOff { retry_step: step };
        }
        return DerivedStatus::Failed;
    }

    if let (Some(action), Some(step)) = (pending_action, pending_step) {
        return DerivedStatus::WaitingAction {
            pending_action: action,
            pending_step: step,
        };
    }

    DerivedStatus::Active
}

pub mod replay;

pub use replay::{replay_explain, replay_explain_for_run};

#[cfg(test)]
mod tests;
