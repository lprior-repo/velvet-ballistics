#![forbid(unsafe_code)]

use vb_core::UtcTimestamp;
use vb_core::errors::CoreError;
use vb_core::ids::RunId;
use vb_core::workflow::{LifecycleCommand, LifecycleState, RunState, check_lifecycle_transition};
use vb_storage::{EventSeq, FjallJournal, JournalEvent, derive_lifecycle_state_from_events};

mod commands;

pub use commands::{cancel, resume, retry};

pub type LifecycleResult<T> = Result<T, CoreError>;

fn current_state_from_journal(
    run: RunId,
    journal: &FjallJournal,
) -> LifecycleResult<LifecycleState> {
    let events = journal
        .events_for_run(run)
        .map_err(|e| CoreError::ReplayCorruption {
            code: CoreError::REPLAY_CORRUPTION_CODE,
            context: format!("failed to read events for run {:?}: {}", run, e),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
        })?;
    Ok(derive_lifecycle_state_from_events(&events))
}

pub fn answer(run: RunId, answer: String, journal: &FjallJournal) -> LifecycleResult<()> {
    let current_state = current_state_from_journal(run, journal)?;

    if current_state == LifecycleState::Completed {
        return Err(CoreError::LifecycleDuplicateRequest {
            code: CoreError::LIFECYCLE_DUPLICATE_REQUEST_CODE,
            context: "run already answered".to_string(),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
            command: Some("answer"),
        });
    }

    if current_state == LifecycleState::WaitingAnswer {
    } else if current_state == LifecycleState::Pending {
        return Err(CoreError::LifecycleInvalidTransition {
            code: CoreError::LIFECYCLE_INVALID_TRANSITION_CODE,
            context: format!("answer not valid from {:?} state", current_state),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
            command: Some("answer"),
        });
    } else {
        return Err(CoreError::LifecycleStaleRequest {
            code: CoreError::LIFECYCLE_STALE_REQUEST_CODE,
            context: format!("answer not valid from {:?} state", current_state),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
            command: Some("answer"),
        });
    }

    if !check_lifecycle_transition(current_state, LifecycleCommand::Answer) {
        return Err(CoreError::LifecycleInvalidTransition {
            code: CoreError::LIFECYCLE_INVALID_TRANSITION_CODE,
            context: format!("answer not valid from {:?} state", current_state),
            timestamp: UtcTimestamp::now(),
            bead_id: Some(run),
            command: Some("answer"),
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

    use std::num::Wrapping;
    let hash = answer.bytes().fold(Wrapping(0u32), |acc, byte| {
        acc * Wrapping(31) + Wrapping(u32::from(byte))
    });
    let answer_symbol = vb_core::ids::SymbolId::new(hash.0 % u32::MAX);
    let event = JournalEvent::RunAnswered {
        run,
        seq: next_seq,
        slot_idx: vb_core::ids::SlotIdx::new(0),
        answer: vb_core::value::ConstValue::Symbol(answer_symbol),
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
                .events_for_run(header.run)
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

trait EventSeqExt {
    fn increment(self) -> Self;
}

impl EventSeqExt for EventSeq {
    fn increment(self) -> Self {
        Self::new(self.get().saturating_add(1))
    }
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
