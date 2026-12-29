use vb_core::ids::RunId;
use vb_storage::{FjallJournal, JournalEvent};

use super::{ReplayExplainEntry, ReplayTimeline, RunReplayTimeline, StatusError};

pub fn replay_explain(journal: &FjallJournal) -> Result<ReplayTimeline, StatusError> {
    let headers = journal
        .run_headers()
        .map_err(|e| StatusError::Inconsistency {
            reason: format!("failed to read run headers: {}", e),
        })?;

    if headers.is_empty() {
        return Ok(ReplayTimeline::Empty);
    }

    let mut runs = Vec::new();
    for header in &headers {
        runs.push(read_run_timeline(journal, header.run)?);
    }

    Ok(ReplayTimeline::Valid { runs })
}

pub fn replay_explain_for_run(
    journal: &FjallJournal,
    run: RunId,
) -> Result<RunReplayTimeline, StatusError> {
    let headers = journal
        .run_headers()
        .map_err(|e| StatusError::Inconsistency {
            reason: format!("failed to read run headers: {}", e),
        })?;

    let header = headers
        .iter()
        .find(|h| h.run == run)
        .ok_or(StatusError::RunNotFound { run_id: run })?;

    read_run_timeline(journal, header.run)
}

fn read_run_timeline(
    journal: &FjallJournal,
    run_id: RunId,
) -> Result<RunReplayTimeline, StatusError> {
    let boundary = || {
        journal
            .latest_durable_snapshot_seq(run_id)
            .map(|seq| seq.map(|s| s.get()))
            .map_err(|e| StatusError::Inconsistency {
                reason: format!("failed to read snapshot boundary for {run_id:?}: {e:?}"),
            })
    };
    // The snapshot and history APIs open separate views. Never label a tail
    // with a boundary that moved while we were reading lifecycle evidence.
    let snapshot_seq = boundary()?;
    let history = journal
        .lifecycle_events(run_id)
        .map_err(|e| StatusError::Inconsistency {
            reason: format!("failed to read lifecycle for {run_id:?}: {e}"),
        })?;
    if boundary()? != snapshot_seq {
        return Err(StatusError::Inconsistency {
            reason: format!("snapshot changed while reading {run_id:?}"),
        });
    }
    let events = vb_storage::recovery::current_attempt_events(&history);
    let lifecycle = vb_storage::derive_lifecycle_state_from_events(&events);
    let entries = events
        .iter()
        .filter(|event| snapshot_seq.is_none_or(|seq| event.seq().get() > seq))
        .map(build_explain_entry)
        .collect();
    Ok(RunReplayTimeline {
        run_id,
        lifecycle,
        snapshot_seq,
        entries,
    })
}

fn build_explain_entry(event: &JournalEvent) -> ReplayExplainEntry {
    use JournalEvent::*;
    let (workflow_digest, step, action) = match event {
        RunAccepted { workflow, .. } => (Some(*workflow), None, None),
        RunAdmission {
            artifact_digest, ..
        }
        | RunAdmissionBudget {
            artifact_digest, ..
        } => (Some(*artifact_digest), None, None),
        RetryCheckpoint { step, .. }
        | StepStarted { step, .. }
        | StepSucceeded { step, .. }
        | StepFailed { step, .. }
        | WaitScheduledEvent { step, .. }
        | AskScheduledEvent { step, .. }
        | AskAnsweredEvent { step, .. }
        | WaitResolvedEvent { step, .. }
        | RetryScheduledEvent { step, .. }
        | AskTimedOutEvent { step, .. }
        | SuspensionDeadlineEvent { step, .. } => (None, Some(step.get()), None),
        ActionScheduled { step, action, .. }
        | ActionCompletedEvent { step, action, .. }
        | ActionFailedEvent { step, action, .. } => (None, Some(step.get()), Some(action.get())),
        ActionScheduledTicket { ticket, .. }
        | ActionCompletedEnvelope { ticket, .. }
        | ActionAbandoned { ticket, .. } => {
            (None, Some(ticket.step.get()), Some(ticket.action.get()))
        }
        PolicyDecisionEvent { decision, .. } => (
            None,
            Some(decision.ticket.step.get()),
            Some(decision.ticket.action.get()),
        ),
        RetryTimerScheduled { step, timer, .. } => (
            None,
            Some(step.get()),
            Some(timer.failed_ticket.action.get()),
        ),
        GateOpenedEvent { gate, .. } => (None, None, Some(gate.action.get())),
        GateOpenedBoundEvent { gate, .. } => (None, None, Some(gate.gate.action.get())),
        GateDecisionEvent { record, .. } => (None, None, Some(record.action.get())),
        GateDecisionBoundEvent { record, .. } => (None, None, Some(record.record.action.get())),
        SlotWrittenEvent { .. }
        | RunCancelled { .. }
        | RunKilled { .. }
        | RunFinished { .. }
        | RunFailedEvent { .. }
        | RunResumed { .. }
        | RunRetried { .. }
        | RunAnswered { .. }
        | RunContinuation { .. }
        | CompatibilityDecisionEvent { .. }
        | TenantAdmissionEvent { .. }
        | RunBudgetOriginEvent { .. } => (None, None, None),
    };
    ReplayExplainEntry {
        seq: event.seq().get(),
        event_type: crate::commands_diff::event_name(event),
        workflow_digest,
        record_kind: Some(event.record_kind()),
        step,
        action,
    }
}
