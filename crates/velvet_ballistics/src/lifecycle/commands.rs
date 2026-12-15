#![forbid(unsafe_code)]

use vb_core::UtcTimestamp;
use vb_core::errors::CoreError;
use vb_core::ids::RunId;
use vb_core::workflow::{LifecycleCommand, LifecycleState, check_lifecycle_transition};
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

use super::{EventSeqExt, LifecycleResult, current_state_from_journal};

pub fn cancel(run: RunId, journal: &FjallJournal) -> LifecycleResult<()> {
    let current_state = current_state_from_journal(run, journal)?;

    if current_state == LifecycleState::Cancelled {
        return Err(CoreError::LifecycleDuplicateRequest {
            code: CoreError::LIFECYCLE_DUPLICATE_REQUEST_CODE,
            context: "run already cancelled".to_string(),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
            command: Some("cancel"),
        });
    }

    if current_state.is_terminal() {
        return Err(CoreError::LifecycleStaleRequest {
            code: CoreError::LIFECYCLE_STALE_REQUEST_CODE,
            context: format!("run already in terminal state {:?}", current_state),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
            command: Some("cancel"),
        });
    }

    if !check_lifecycle_transition(current_state, LifecycleCommand::Cancel) {
        return Err(CoreError::LifecycleInvalidTransition {
            code: CoreError::LIFECYCLE_INVALID_TRANSITION_CODE,
            context: format!("cancel not valid from {:?} state", current_state),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
            command: Some("cancel"),
        });
    }

    let next_seq = journal
        .events_for_run(run)
        .map_err(|e| CoreError::JournalWriteFailure {
            code: CoreError::JOURNAL_WRITE_FAILURE_CODE,
            context: format!("failed to read events: {}", e),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
        })?
        .last()
        .map(|e| e.seq().increment())
        .unwrap_or(EventSeq::ZERO);

    let event = JournalEvent::RunCancelled {
        run,
        seq: next_seq,
        attempt: 1,
        reason: None,
    };

    journal
        .append_journaled(&event)
        .map_err(|e| CoreError::JournalWriteFailure {
            code: CoreError::JOURNAL_WRITE_FAILURE_CODE,
            context: e.to_string(),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
        })?;

    Ok(())
}
pub fn resume(run: RunId, journal: &FjallJournal) -> LifecycleResult<()> {
    let current_state = current_state_from_journal(run, journal)?;

    if current_state == LifecycleState::Active {
        return Err(CoreError::LifecycleDuplicateRequest {
            code: CoreError::LIFECYCLE_DUPLICATE_REQUEST_CODE,
            context: "run already active".to_string(),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
            command: Some("resume"),
        });
    }

    let is_resumable = current_state == LifecycleState::Cancelled
        || current_state == LifecycleState::WaitingAnswer;

    if is_resumable {
    } else if current_state == LifecycleState::Completed {
        return Err(CoreError::LifecycleStaleRequest {
            code: CoreError::LIFECYCLE_STALE_REQUEST_CODE,
            context: format!("resume not valid from {:?} state", current_state),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
            command: Some("resume"),
        });
    } else {
        return Err(CoreError::LifecycleInvalidTransition {
            code: CoreError::LIFECYCLE_INVALID_TRANSITION_CODE,
            context: format!("resume not valid from {:?} state", current_state),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
            command: Some("resume"),
        });
    }

    let next_seq = journal
        .events_for_run(run)
        .map_err(|e| CoreError::JournalWriteFailure {
            code: CoreError::JOURNAL_WRITE_FAILURE_CODE,
            context: format!("failed to read events: {}", e),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
        })?
        .last()
        .map(|e| e.seq().increment())
        .unwrap_or(EventSeq::ZERO);

    let event = JournalEvent::RunResumed {
        run,
        seq: next_seq,
        timestamp: UtcTimestamp::now(),
    };

    journal
        .append_journaled(&event)
        .map_err(|e| CoreError::JournalWriteFailure {
            code: CoreError::JOURNAL_WRITE_FAILURE_CODE,
            context: e.to_string(),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
        })?;

    Ok(())
}
pub fn retry(run: RunId, journal: &FjallJournal) -> LifecycleResult<()> {
    let current_state = current_state_from_journal(run, journal)?;

    if current_state == LifecycleState::Active {
        return Err(CoreError::LifecycleDuplicateRequest {
            code: CoreError::LIFECYCLE_DUPLICATE_REQUEST_CODE,
            context: "run already retried".to_string(),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
            command: Some("retry"),
        });
    }

    if current_state.is_terminal() {
        return Err(CoreError::LifecycleStaleRequest {
            code: CoreError::LIFECYCLE_STALE_REQUEST_CODE,
            context: format!("retry not valid from {:?} state", current_state),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
            command: Some("retry"),
        });
    }

    if !check_lifecycle_transition(current_state, LifecycleCommand::Retry) {
        return Err(CoreError::LifecycleInvalidTransition {
            code: CoreError::LIFECYCLE_INVALID_TRANSITION_CODE,
            context: format!("retry not valid from {:?} state", current_state),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
            command: Some("retry"),
        });
    }

    let next_seq = journal
        .events_for_run(run)
        .map_err(|e| CoreError::JournalWriteFailure {
            code: CoreError::JOURNAL_WRITE_FAILURE_CODE,
            context: format!("failed to read events: {}", e),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
        })?
        .last()
        .map(|e| e.seq().increment())
        .unwrap_or(EventSeq::ZERO);

    let event = JournalEvent::RunRetried {
        run,
        seq: next_seq,
        timestamp: UtcTimestamp::now(),
    };

    journal
        .append_journaled(&event)
        .map_err(|e| CoreError::JournalWriteFailure {
            code: CoreError::JOURNAL_WRITE_FAILURE_CODE,
            context: e.to_string(),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
        })?;

    Ok(())
}
