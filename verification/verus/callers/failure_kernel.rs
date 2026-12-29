const CALLS: [&str; 3] = ["failure_kernel::failure_batch", "failure_kernel::retry_offer", "failure_kernel::retry_executed"];

#[path = "crates/vb_runtime/src/shard/run_failure.rs"]
mod run_failure {
impl Shard {
    pub(crate) fn plan_run_failure(
        &self,
        run: RunId,
        before: FailurePrefix,
        retry_step: StepIdx,
        state: &RunState,
        gate: BudgetGate,
    ) -> RuntimeResult<Option<FailurePlan>> {
        let failure = self.project_failure(run, before, state)?;
        let over_budget = Self::journal_bytes_exceeds_budget(state, failure.projected);
        let mut next = state.clone();
        next.journal_bytes_written = failure.projected;
        let checkpoint =
            self.failed_run_checkpoint(run, retry_step, failure.position, &mut next)?;
        let batch = failure_batch(
            gate == BudgetGate::Enforced,
            over_budget,
            checkpoint.is_ok(),
        );
        if batch == FailureBatch::OverBudget {
            return Ok(None);
        }
        Ok(Some(FailurePlan::finish(failure.event, next, checkpoint)))
    }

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
        let site = Self::checkpoint_site(run, step, failed_seq, state, batched_bytes)?;
        Ok(
            RunCheckpointV1::capture(run, digest, attempt, step, failed_seq.get(), state)
                .map_err(|_| RetryWithheld::StateRejected)
                .and_then(|mut checkpoint| {
                    checkpoint.frame.executed = retry_executed(checkpoint.frame.executed, asked);
                    self.encode_retry_checkpoint(checkpoint, site)
                }),
        )
    }

    fn fits_failure_batch(&self, bytes: u64) -> bool {
        let limit = u64::from(vb_storage::MAX_JOURNAL_EVENT_PAYLOAD_BYTES)
            .saturating_sub(BATCH_HEADER_ROOM);
        self.journal.storage_journal().is_none() || bytes <= limit
    }

}
}

#[path = "crates/vb_runtime/src/shard/run_failure.rs"]
mod run_failure {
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

}

#[path = "crates/vb_runtime/src/shard/run_failure/planning.rs"]
mod planning {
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
}
