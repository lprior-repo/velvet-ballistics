#![forbid(unsafe_code)]

use core::num::NonZeroU16;

use vb_core::StepState;
use vb_core::frame::RunFrame;
use vb_core::ids::{RunId, StepIdx, WorkflowDigest};
use vb_storage::EventSeq;

use crate::journal::RuntimeJournalEvent;
use crate::run_checkpoint::RunCheckpointV1;
use crate::shard::failure_kernel::{
    FailureBatch, RetryOffer, failure_batch, retry_executed, retry_offer,
};
use crate::shard::types::{RunState, Shard};
use crate::{RuntimeError, RuntimeResult};

/// Why a failed run was journaled without a retry checkpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryWithheld {
    /// The run has no accepted admission, and a retry is refused without one.
    NoAdmission,
    /// The run attempt counter has no next value.
    AttemptsExhausted,
    /// The failed step already left the states a retry may run again, or it is a
    /// wait without a successor, which fails the same way every time.
    StepNotRetryable,
    /// The run state fails the validation a retry repeats on the checkpoint.
    StateRejected,
    /// The checkpoint cannot be encoded within the batch of the failure.
    Unencodable,
    /// The history of the run has no room for another attempt.
    HistoryFull,
}

/// Bytes of a batch set aside for its record headers.
const BATCH_HEADER_ROOM: u64 = 1_024;

/// Whether the journal byte budget gates a failure batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BudgetGate {
    Enforced,
    Waived,
}

/// Events that precede RunFailed in the same batch.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FailurePrefix {
    pub(crate) events: usize,
    pub(crate) bytes: u64,
}

/// The rest of a failure batch, and the run as it is once that batch is durable.
#[derive(Debug)]
pub(crate) struct FailurePlan {
    pub(crate) tail: Vec<RuntimeJournalEvent>,
    state: RunState,
    withheld: Option<RetryWithheld>,
}

/// Position and accounting of a checkpoint inside its batch.
#[derive(Clone, Copy)]
struct CheckpointSite {
    run: RunId,
    step: StepIdx,
    seq: EventSeq,
    base_bytes: u64,
    /// Bytes the batch already holds: the prefix and RunFailed.
    batched_bytes: u64,
}

impl Shard {
    /// Appends `prefix`, RunFailed and the retry checkpoint as one batch.
    /// Returns the failed run, or `None` when the enforced budget has no room.
    /// On `None` or an error neither the journal nor the shard has changed.
    pub(crate) fn commit_run_failure(
        &mut self,
        run: RunId,
        prefix: &[RuntimeJournalEvent],
        retry_step: StepIdx,
        state: &RunState,
        gate: BudgetGate,
    ) -> RuntimeResult<Option<RunState>> {
        let before = FailurePrefix {
            events: prefix.len(),
            bytes: self.journal_batch_bytes(prefix)?,
        };
        let Some(plan) = self.plan_run_failure(run, before, retry_step, state, gate)? else {
            return Ok(None);
        };
        self.commit_failure_plan(run, plan, |shard, tail| {
            shard.append_journal_event_batch(&[prefix, tail].concat())
        })
        .map(Some)
    }

    /// Like `commit_run_failure`, but a budget without room for `prefix` drops
    /// the prefix instead of the failure. The flag says whether it was kept.
    pub(crate) fn commit_run_failure_within_budget(
        &mut self,
        run: RunId,
        prefix: &[RuntimeJournalEvent],
        retry_step: StepIdx,
        state: &RunState,
    ) -> RuntimeResult<(RunState, bool)> {
        if let Some(failed) =
            self.commit_run_failure(run, prefix, retry_step, state, BudgetGate::Enforced)?
        {
            return Ok((failed, true));
        }
        self.commit_budget_failure(run, retry_step, state)
            .map(|failed| (failed, false))
    }

    /// Fails a run whose journal byte budget is spent. The budget does not gate it.
    pub(crate) fn commit_budget_failure(
        &mut self,
        run: RunId,
        retry_step: StepIdx,
        state: &RunState,
    ) -> RuntimeResult<RunState> {
        self.commit_run_failure(run, &[], retry_step, state, BudgetGate::Waived)?
            .ok_or(RuntimeError::UnsupportedOperation {
                operation: "waived_failure_budget",
            })
    }

    pub(crate) fn plan_run_failure(
        &self,
        run: RunId,
        before: FailurePrefix,
        retry_step: StepIdx,
        state: &RunState,
        gate: BudgetGate,
    ) -> RuntimeResult<Option<FailurePlan>> {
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
        let over_budget = Self::journal_bytes_exceeds_budget(state, projected);
        let mut next = state.clone();
        next.journal_bytes_written = projected;
        let checkpoint = self.failed_run_checkpoint(
            run,
            retry_step,
            (
                failed_seq,
                projected.saturating_sub(state.journal_bytes_written),
            ),
            &mut next,
        )?;
        let batch = failure_batch(
            gate == BudgetGate::Enforced,
            over_budget,
            checkpoint.is_ok(),
        );
        if batch == FailureBatch::OverBudget {
            return Ok(None);
        }
        let mut tail = vec![failed];
        let withheld = match checkpoint {
            Ok((event, bytes)) => {
                tail.push(event);
                next.journal_bytes_written = bytes;
                None
            }
            Err(reason) => Some(reason),
        };
        Ok(Some(FailurePlan {
            tail,
            state: next,
            withheld,
        }))
    }

    /// Runs `append` for the planned tail. Everything that can refuse runs first.
    pub(crate) fn commit_failure_plan(
        &mut self,
        run: RunId,
        plan: FailurePlan,
        append: impl FnOnce(&mut Self, &[RuntimeJournalEvent]) -> RuntimeResult<()>,
    ) -> RuntimeResult<RunState> {
        if plan.withheld.is_some() {
            self.reserve_retry_withheld_slot()?;
        }
        append(self, &plan.tail)?;
        if let Some(reason) = plan.withheld {
            self.record_retry_withheld(run, reason);
        }
        Ok(plan.state)
    }

    /// Marks the failed step and encodes the checkpoint that follows RunFailed.
    /// The outer error is a journal without room for the pair.
    fn failed_run_checkpoint(
        &self,
        run: RunId,
        step: StepIdx,
        (failed_seq, batched_bytes): (EventSeq, u64),
        state: &mut RunState,
    ) -> RuntimeResult<Result<(RuntimeJournalEvent, u64), RetryWithheld>> {
        let asked = matches!(state.frame.step_state(step), Ok(StepState::Asking));
        let step_failed = fail_step(&mut state.frame, step)
            && !crate::shard::helpers::timer::wait_without_successor(state, step);
        if !self.history_has_room(run) {
            return Ok(Err(RetryWithheld::HistoryFull));
        }
        let (digest, attempt) = match retry_authority(state, step_failed) {
            Ok(authority) => authority,
            Err(reason) => return Ok(Err(reason)),
        };
        let seq = Self::journal_sequence_after(failed_seq, 1)?;
        let _after_batch = Self::journal_sequence_after(seq, 1)?;
        let site = CheckpointSite {
            run,
            step,
            seq,
            base_bytes: state.journal_bytes_written,
            batched_bytes,
        };
        Ok(
            RunCheckpointV1::capture(run, digest, attempt, step, failed_seq.get(), state)
                .map_err(|_| RetryWithheld::StateRejected)
                .and_then(|mut checkpoint| {
                    checkpoint.frame.executed = retry_executed(checkpoint.frame.executed, asked);
                    self.encode_retry_checkpoint(checkpoint, site)
                }),
        )
    }

    /// The checkpoint counts its own bytes, and the count changes its length,
    /// so encode until the stored count is stable.
    fn encode_retry_checkpoint(
        &self,
        mut checkpoint: RunCheckpointV1,
        site: CheckpointSite,
    ) -> Result<(RuntimeJournalEvent, u64), RetryWithheld> {
        for _ in 0..32 {
            let event = retry_checkpoint_event(&checkpoint, site)?;
            let bytes = self
                .failure_event_bytes(&event, site.seq)
                .map_err(|_| RetryWithheld::Unencodable)?;
            if !self.fits_failure_batch(site.batched_bytes.saturating_add(bytes)) {
                return Err(RetryWithheld::Unencodable);
            }
            let total = site
                .base_bytes
                .checked_add(bytes)
                .ok_or(RetryWithheld::Unencodable)?;
            if total == checkpoint.journal_bytes_written {
                return Ok((event, total));
            }
            checkpoint.journal_bytes_written = total;
        }
        Err(RetryWithheld::Unencodable)
    }

    fn failure_event_bytes(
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

    /// One batch holds as many bytes as one record. A batch over the limit would be
    /// refused on every attempt, and then the run could never fail.
    fn fits_failure_batch(&self, bytes: u64) -> bool {
        let limit = u64::from(vb_storage::MAX_JOURNAL_EVENT_PAYLOAD_BYTES)
            .saturating_sub(BATCH_HEADER_ROOM);
        self.journal.storage_journal().is_none() || bytes <= limit
    }

    /// The reason a run that failed on this shard cannot be retried.
    /// Kept for as many runs as the shard keeps terminal runs.
    #[must_use]
    pub fn retry_withheld(&self, run: RunId) -> Option<RetryWithheld> {
        self.control.retry_withheld.get(&run).copied()
    }

    fn reserve_retry_withheld_slot(&mut self) -> RuntimeResult<()> {
        self.control.retry_withheld.try_reserve(1).map_err(|_| {
            RuntimeError::ActiveRunCapacityExceeded {
                capacity: self.max_active_runs,
            }
        })
    }

    /// Drops the oldest reason of a full table, only once the failure is durable.
    fn record_retry_withheld(&mut self, run: RunId, reason: RetryWithheld) {
        let reasons = &mut self.control.retry_withheld;
        if !super::run_table::has_room(reasons.len(), self.max_active_runs)
            && !reasons.contains_key(&run)
        {
            let _oldest = reasons.shift_remove_index(0);
        }
        reasons.insert(run, reason);
    }
}

/// A suspended step passes through Running, the only state it can fail from.
fn fail_step(frame: &mut RunFrame, step: StepIdx) -> bool {
    if matches!(
        frame.step_state(step),
        Ok(StepState::Waiting | StepState::Asking)
    ) && frame.mark_running(step).is_err()
    {
        return false;
    }
    frame.mark_failed(step).is_ok()
}

fn retry_authority(
    state: &RunState,
    step_failed: bool,
) -> Result<(WorkflowDigest, NonZeroU16), RetryWithheld> {
    let admission = state.admission.as_ref();
    let withheld = match retry_offer(admission.is_some(), state.run_attempt.get(), step_failed) {
        RetryOffer::Offered => {
            return admission
                .map(crate::admission::RunAdmission::artifact_digest)
                .zip(state.run_attempt.checked_add(1))
                .ok_or(RetryWithheld::NoAdmission);
        }
        RetryOffer::NoAdmission => RetryWithheld::NoAdmission,
        RetryOffer::AttemptsExhausted => RetryWithheld::AttemptsExhausted,
        RetryOffer::StepNotRetryable => RetryWithheld::StepNotRetryable,
    };
    Err(withheld)
}

fn retry_checkpoint_event(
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
