use core::num::NonZeroU16;

use vb_core::ids::{RunId, StepIdx};

use crate::journal::RuntimeJournalEvent;
use crate::run_checkpoint::RunCheckpointV1;
use crate::trace::TraceEvent;
use crate::{RuntimeError, RuntimeResult};

use crate::shard::failure_kernel;
use crate::shard::types::RunState;

/// Result of appending a run failure together with its retry checkpoint.
#[derive(Debug)]
pub(crate) enum RunFailureCommit {
    /// The batch is durable; the state carries the checkpointed frame.
    Committed(Box<RunState>),
    /// The enforced journal byte budget refused the batch before any append.
    BudgetExceeded(Box<RunState>),
}

/// Whether the journal byte budget gates a failure batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BudgetGate {
    Enforced,
    Waived,
}

/// Identifies the checkpoint event that follows a failed run's pending events.
#[derive(Debug, Clone, Copy)]
struct CheckpointIdentity {
    run: RunId,
    attempt: NonZeroU16,
    step: StepIdx,
}

fn run_failed_batch(
    run: RunId,
    mut prefix: Vec<RuntimeJournalEvent>,
    state: &RunState,
) -> Vec<RuntimeJournalEvent> {
    prefix.push(RuntimeJournalEvent::RunFailed {
        run,
        attempt: state.run_attempt.get(),
    });
    prefix
}

impl crate::shard::Shard {
    pub(crate) fn finish_run_after_journaled(
        &mut self,
        run: RunId,
        state: RunState,
    ) -> RuntimeResult<()> {
        self.control
            .completion_capture
            .capture_terminal(run, &state);
        let _removed_timer = self.pending_timer_remove(run);
        let _removed_action = self.pending_action_remove(run);
        self.clear_pending_ask_authority(run);
        self.retire_run_gates(run);
        self.counters.inc_completed();
        self.add_executed_step_delta(run, state.frame.executed());
        self.trace_ring.push(TraceEvent::RunFinished { run });
        self.release_frame(state.frame);
        self.discard_journal_sequence(run);
        self.clear_executed_step_accounting(run);
        self.fencing_tokens.remove(run);
        self.complete_terminal_cleanup(run)
    }

    pub(crate) fn fail_run_state_after_journaled(
        &mut self,
        run: RunId,
        state: RunState,
    ) -> RuntimeResult<()> {
        let _removed_timer = self.pending_timer_remove(run);
        let _removed_action = self.pending_action_remove(run);
        self.clear_pending_ask_authority(run);
        self.retire_run_gates(run);
        self.counters.inc_failed();
        self.add_executed_step_delta(run, state.frame.executed());
        self.trace_ring.push(TraceEvent::RunFailed { run });
        self.release_frame(state.frame);
        self.discard_journal_sequence(run);
        self.clear_executed_step_accounting(run);
        self.fencing_tokens.remove(run);
        let cleanup = self.complete_terminal_cleanup(run);
        self.runtime_state_remove(run);
        cleanup
    }

    /// Runs after a terminal event is durable. Every step is attempted, so a
    /// refused membership insert cannot skip the checkout or quota release.
    fn complete_terminal_cleanup(&mut self, run: RunId) -> RuntimeResult<()> {
        let membership = self.terminal_runs_insert(run).map(|_| ());
        self.checked_out_run_remove(run);
        let quota = self.release_state_quota(run);
        membership.and(quota)
    }

    /// Appends `prefix`, then RunFailed, then the retry checkpoint, as one batch.
    /// A refusal hands the state back unchanged so the caller can restore it.
    pub(crate) fn commit_run_failure(
        &mut self,
        run: RunId,
        prefix: Vec<RuntimeJournalEvent>,
        retry_step: StepIdx,
        state: RunState,
        gate: BudgetGate,
    ) -> Result<RunFailureCommit, (Box<RunState>, RuntimeError)> {
        let events = run_failed_batch(run, prefix, &state);
        let pending = match self.journal_bytes_after_append(&state, &events) {
            Ok(projected) => projected,
            Err(error) => return Err((Box::new(state), error)),
        };
        let budget_refused = failure_kernel::budget_refuses(
            gate == BudgetGate::Enforced,
            Self::journal_bytes_exceeds_budget(&state, pending),
        );
        let built = self.checkpointed_failure_batch(run, retry_step, &state, pending, events);
        let commits = failure_kernel::checkpoint_commits(budget_refused, built.is_ok());
        if budget_refused {
            return Ok(RunFailureCommit::BudgetExceeded(Box::new(state)));
        }
        match built {
            Ok((batch, prepared)) if commits => match self.append_journal_event_batch(&batch) {
                Ok(()) => Ok(RunFailureCommit::Committed(Box::new(prepared))),
                Err(error) => Err((Box::new(state), error)),
            },
            Ok(_) => Err((
                Box::new(state),
                RuntimeError::RetryCheckpointUnencodable { run },
            )),
            Err(error) => Err((Box::new(state), error)),
        }
    }

    /// Returns the pending events plus a checkpoint event whose bytes and
    /// sequence position follow them. The returned state is the checkpointed copy.
    fn checkpointed_failure_batch(
        &self,
        run: RunId,
        retry_step: StepIdx,
        state: &RunState,
        pending: u64,
        mut events: Vec<RuntimeJournalEvent>,
    ) -> RuntimeResult<(Vec<RuntimeJournalEvent>, RunState)> {
        let mut prepared = state.clone();
        prepared.journal_bytes_written = pending;
        let Some(prior_seq) = self.pending_tail_seq(run, events.len()) else {
            return Ok((events, prepared));
        };
        let Some((mut checkpoint, attempt)) =
            Self::capture_retry_checkpoint_value(run, retry_step, &mut prepared, prior_seq)
        else {
            return Ok((events, prepared));
        };
        let identity = CheckpointIdentity {
            run,
            attempt,
            step: retry_step,
        };
        let (event, next) =
            self.checkpoint_event_after(&mut checkpoint, identity, &events, pending)?;
        events.push(event);
        prepared.journal_bytes_written = next;
        Ok((events, prepared))
    }

    /// Sequence of the last of `pending` events that are not yet appended.
    fn pending_tail_seq(&self, run: RunId, pending: usize) -> Option<u64> {
        let count = u64::try_from(pending).ok()?;
        self.journal_sequence_for(run)
            .get()
            .checked_add(count)?
            .checked_sub(1)
    }

    pub(crate) fn fail_run_state_with_retry_checkpoint(
        &mut self,
        run: RunId,
        retry_step: StepIdx,
        mut state: RunState,
    ) -> RuntimeResult<()> {
        let checkpoint_result = self.capture_retry_checkpoint(run, retry_step, &mut state);
        self.fail_run_state_after_journaled(run, state)?;
        checkpoint_result
    }

    /// Appends a checkpoint alone, for a run whose RunFailed is already durable.
    pub(crate) fn capture_retry_checkpoint(
        &mut self,
        run: RunId,
        retry_step: StepIdx,
        state: &mut RunState,
    ) -> RuntimeResult<()> {
        let pending = state.journal_bytes_written;
        let (batch, prepared) =
            self.checkpointed_failure_batch(run, retry_step, state, pending, Vec::new())?;
        for event in batch {
            self.append_journal_event(event)?;
        }
        *state = prepared;
        Ok(())
    }

    fn capture_retry_checkpoint_value(
        run: RunId,
        retry_step: StepIdx,
        state: &mut RunState,
        prior_seq: u64,
    ) -> Option<(RunCheckpointV1, NonZeroU16)> {
        if state.frame.mark_failed(retry_step).is_err() {
            return None;
        }
        let (artifact_digest, next_attempt) = Self::retry_checkpoint_context(state)?;
        let checkpoint = RunCheckpointV1::capture(
            run,
            artifact_digest,
            next_attempt,
            retry_step,
            prior_seq,
            state,
        )
        .ok()?;
        Some((checkpoint, next_attempt))
    }

    fn retry_checkpoint_context(
        state: &RunState,
    ) -> Option<(vb_core::ids::WorkflowDigest, NonZeroU16)> {
        let artifact_digest = state.admission.as_ref()?.artifact_digest();
        let next_attempt = state
            .run_attempt
            .get()
            .checked_add(1)
            .and_then(NonZeroU16::new)?;
        Some((artifact_digest, next_attempt))
    }

    fn checkpoint_event_after(
        &self,
        checkpoint: &mut RunCheckpointV1,
        identity: CheckpointIdentity,
        pending: &[RuntimeJournalEvent],
        base: u64,
    ) -> RuntimeResult<(RuntimeJournalEvent, u64)> {
        let mut stored = base;
        for _ in 0..32 {
            let (event, next) =
                self.checkpoint_event_at(checkpoint, identity, pending, base, stored)?;
            if next == stored {
                return Ok((event, next));
            }
            stored = next;
        }
        Err(RuntimeError::RetryCheckpointUnencodable { run: identity.run })
    }

    fn checkpoint_event_at(
        &self,
        checkpoint: &mut RunCheckpointV1,
        identity: CheckpointIdentity,
        pending: &[RuntimeJournalEvent],
        base: u64,
        stored: u64,
    ) -> RuntimeResult<(RuntimeJournalEvent, u64)> {
        checkpoint.journal_bytes_written = stored;
        let payload = postcard::to_allocvec(&*checkpoint)
            .map_err(|_| RuntimeError::RetryCheckpointUnencodable { run: identity.run })?;
        let payload_digest = *blake3::hash(&payload).as_bytes();
        let event = RuntimeJournalEvent::RetryCheckpoint {
            run: identity.run,
            attempt: identity.attempt.get(),
            step: identity.step,
            payload_digest,
            payload,
        };
        let event_bytes = self.checkpoint_bytes_after(pending, &event)?;
        let next = base
            .checked_add(event_bytes)
            .ok_or(RuntimeError::EncodeFailed)?;
        Ok((event, next))
    }

    /// Bytes the event adds once it follows `pending`, at the sequence it will take.
    fn checkpoint_bytes_after(
        &self,
        pending: &[RuntimeJournalEvent],
        event: &RuntimeJournalEvent,
    ) -> RuntimeResult<u64> {
        let mut batch = pending.to_vec();
        batch.push(event.clone());
        let with_event = self.journal_batch_bytes(&batch)?;
        let without = self.journal_batch_bytes(pending)?;
        with_event
            .checked_sub(without)
            .ok_or(RuntimeError::EncodeFailed)
    }

    pub(crate) fn rollback_run_state_preserving_error(
        &mut self,
        operation: &'static str,
        run: RunId,
        state: RunState,
        original: RuntimeError,
    ) -> RuntimeResult<()> {
        match self.run_state_insert(run, state) {
            Ok(_) => Err(original),
            Err(rollback) => Err(RuntimeError::rollback_failed(operation, original, rollback)),
        }
    }
}
