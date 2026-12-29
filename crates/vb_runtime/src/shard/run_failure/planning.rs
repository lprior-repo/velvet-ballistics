//! Sequence positions and byte accounting for a failure batch.
use super::{CheckpointSite, FailurePlan, FailurePrefix, RetryWithheld};
use crate::journal::RuntimeJournalEvent;
use crate::run_checkpoint::RunCheckpointV1;
use crate::shard::types::{RunState, Shard};
use crate::{RuntimeError, RuntimeResult};
use vb_core::StepState;
use vb_core::frame::RunFrame;
use vb_core::ids::{RunId, StepIdx};
use vb_storage::EventSeq;

pub(super) struct Projection {
    pub(super) event: RuntimeJournalEvent,
    pub(super) projected: u64,
    /// Sequence of RunFailed and bytes in its batch so far.
    pub(super) position: (EventSeq, u64),
}

impl Shard {
    pub(super) fn project_failure(
        &self,
        run: RunId,
        before: FailurePrefix,
        state: &RunState,
    ) -> RuntimeResult<Projection> {
        let failed = RuntimeJournalEvent::RunFailed {
            run,
            attempt: state.run_attempt.get(),
        };
        let failed_seq =
            Self::journal_sequence_after(self.journal_sequence_for(run), before.events)?;
        let failed_bytes = self.failure_event_bytes(&failed, failed_seq)?;
        let projected = state
            .journal_bytes_written
            .checked_add(before.bytes)
            .and_then(|bytes| bytes.checked_add(failed_bytes))
            .ok_or(RuntimeError::EncodeFailed)?;
        let batched_bytes = projected.saturating_sub(state.journal_bytes_written);
        Ok(Projection {
            event: failed,
            projected,
            position: (failed_seq, batched_bytes),
        })
    }

    pub(super) fn checkpoint_site(
        run: RunId,
        step: StepIdx,
        failed_seq: EventSeq,
        state: &RunState,
        batched_bytes: u64,
    ) -> RuntimeResult<CheckpointSite> {
        let seq = Self::journal_sequence_after(failed_seq, 1)?;
        let _after_batch = Self::journal_sequence_after(seq, 1)?;
        Ok(CheckpointSite {
            run,
            step,
            seq,
            base_bytes: state.journal_bytes_written,
            batched_bytes,
        })
    }

    pub(super) fn failure_event_bytes(
        &self,
        event: &RuntimeJournalEvent,
        seq: EventSeq,
    ) -> RuntimeResult<u64> {
        crate::journal::charged_batch_bytes(
            self.journal.as_ref(),
            core::slice::from_ref(event),
            seq,
        )
    }
}

impl FailurePlan {
    pub(super) fn finish(
        failed: RuntimeJournalEvent,
        mut next: RunState,
        checkpoint: Result<(RuntimeJournalEvent, u64), RetryWithheld>,
    ) -> Self {
        let mut tail = vec![failed];
        let withheld = match checkpoint {
            Ok((event, bytes)) => {
                tail.push(event);
                next.journal_bytes_written = bytes;
                None
            }
            Err(reason) => Some(reason),
        };
        Self {
            tail,
            state: next,
            withheld,
        }
    }
}

/// A suspended step passes through Running, the only state it can fail from.
pub(super) fn fail_step(frame: &mut RunFrame, step: StepIdx) -> bool {
    if matches!(
        frame.step_state(step),
        Ok(StepState::Waiting | StepState::Asking)
    ) && frame.mark_running(step).is_err()
    {
        return false;
    }
    frame.mark_failed(step).is_ok()
}

pub(super) fn retry_checkpoint_event(
    checkpoint: &RunCheckpointV1,
    site: CheckpointSite,
) -> Result<RuntimeJournalEvent, RetryWithheld> {
    let payload = postcard::to_allocvec(checkpoint).map_err(|_| RetryWithheld::Unencodable)?;
    Ok(RuntimeJournalEvent::RetryCheckpoint {
        run: site.run,
        attempt: checkpoint.run_attempt.get(),
        step: site.step,
        payload_digest: *blake3::hash(&payload).as_bytes(),
        payload,
    })
}
