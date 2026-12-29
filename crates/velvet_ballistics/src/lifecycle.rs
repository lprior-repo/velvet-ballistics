#![forbid(unsafe_code)]

use vb_core::UtcTimestamp;
use vb_core::errors::CoreError;
use vb_core::ids::RunId;
use vb_core::workflow::RunState;
use vb_storage::{FjallJournal, derive_lifecycle_state_from_events};

mod commands;

pub use commands::{AnswerValue, JournalCommand, answer, cancel, resume, resume_with_clock, retry};

pub type LifecycleResult<T> = Result<T, CoreError>;

/// The run attempt a run is on. Shared with replay and recovery through `vb_storage`.
#[must_use]
pub fn current_attempt(events: &[vb_storage::JournalEvent]) -> u16 {
    vb_storage::recovery::run_attempt(events)
}

/// Whether the run's current attempt has ended, and no resume or retry has reopened it.
#[must_use]
pub fn run_is_over(events: &[vb_storage::JournalEvent]) -> bool {
    use vb_storage::JournalEvent;
    let current_events = vb_storage::recovery::current_attempt_events(events);
    let attempt = current_attempt(&current_events);
    for event in current_events.iter().rev() {
        match event {
            JournalEvent::RunResumed { .. } | JournalEvent::RunRetried { .. } => return false,
            JournalEvent::RunAnswered { .. } => return true,
            _ if event.attempt() == Some(attempt)
                && vb_storage::recovery::is_terminal_event(event) =>
            {
                return true;
            }
            _ => {}
        }
    }
    false
}

pub fn replay(journal: &FjallJournal) -> LifecycleResult<Vec<RunState>> {
    let headers = journal
        .run_headers()
        .map_err(|e| CoreError::ReplayCorruption {
            code: CoreError::REPLAY_CORRUPTION_CODE,
            context: format!("failed to read run headers: {}", e),
            timestamp: UtcTimestamp::now(),
            bead_id: None,
        })?;

    let mut states = Vec::new();
    for header in &headers {
        let events =
            journal
                .lifecycle_events(header.run)
                .map_err(|e| CoreError::ReplayCorruption {
                    code: CoreError::REPLAY_CORRUPTION_CODE,
                    context: format!("replay corruption for run {:?}: {}", header.run, e),
                    timestamp: UtcTimestamp::now(),
                    bead_id: Some(header.run),
                })?;
        let lifecycle = derive_lifecycle_state_from_events(&events);
        states.push(RunState {
            run_id: header.run,
            lifecycle,
        });
    }

    Ok(states)
}

pub mod test_helpers {
    use super::*;

    #[allow(unreachable_pub)]
    pub fn create_run_header(
        journal: &FjallJournal,
        run: RunId,
    ) -> Result<(), vb_storage::JournalError> {
        use vb_core::WorkflowDigest;
        use vb_core::WorkflowId;
        let header = vb_storage::RunHeaderRecord {
            run,
            workflow_id: WorkflowId::new(1),
            compiled_digest: WorkflowDigest::from_bytes([0x42u8; 32]),
            status: 1,
            accepted_at_ms: 0,
        };
        journal.put_run_header(&header)
    }
}
