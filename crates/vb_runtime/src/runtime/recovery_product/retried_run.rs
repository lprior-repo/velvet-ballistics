use super::*;
use crate::run_checkpoint::RunCheckpointV1;
use std::num::NonZeroU16;
use vb_storage::JournalEvent;
use vb_storage::recovery::complete_scalar::RetryRewindPoint;

/// A run that an operator retried, with every attempt in its history shown to
/// start from the durable checkpoint that authorised it.
pub(super) struct RetriedRun {
    attempt: NonZeroU16,
    points: Vec<RetryRewindPoint>,
}

pub(in crate::runtime) fn was_retried(events: &[JournalEvent]) -> bool {
    events
        .iter()
        .any(|event| matches!(event, JournalEvent::RetryCheckpoint { .. }))
}

impl RetriedRun {
    /// Returns nothing for a run in its first attempt.
    pub(super) fn prove(
        run: RunId,
        prefix: &RecoveryPrefixEvidence,
        recovered: &RecoveryArtifactWorkflow,
        origin: Option<u64>,
    ) -> RuntimeResult<Option<Self>> {
        let events = without_unused_checkpoint(&prefix.events);
        if !was_retried(events) {
            return Ok(None);
        }
        attempts::RunAttemptAuthority::validate(events)?;
        let mut points = Vec::new();
        for (index, event) in events.iter().enumerate() {
            if let JournalEvent::RetryCheckpoint { step, attempt, .. } = event {
                let checkpoint = durable_checkpoint(run, events, event)?;
                retry_recovery::validate_operator_checkpoint(run, &checkpoint, prefix, recovered)?;
                let covered = events.get(..=index).ok_or_else(checkpoint_mismatch)?;
                validate_accounting(covered, &checkpoint, origin)?;
                points.push(rewind_point(*attempt, *step, checkpoint));
            }
        }
        Ok(Some(Self {
            attempt: latest_attempt(events)?,
            points,
        }))
    }

    /// Replays every attempt. The replay refuses a history whose state at a
    /// retry differs from the checkpoint that the retry started from.
    pub(super) fn replay(
        &self,
        events: &[JournalEvent],
        workflow: &CompiledWorkflow,
        inputs: &crate::recovery::RecoveredRetainedInputs,
    ) -> RuntimeResult<RecoveredSeedEvidence> {
        let evidence = vb_storage::recovery::replay_retried_run(
            events,
            workflow,
            inputs.initial_inputs(),
            inputs.store_checkpoint().as_ref(),
            &self.points,
        )
        .map_err(|error| RuntimeError::Recovery {
            error: error.to_string(),
        })?;
        Ok(RecoveredSeedEvidence {
            run_attempt: self.attempt,
            ..Runtime::replayed_seed_evidence(events, workflow, evidence)?
        })
    }

}

/// A checkpoint that no attempt started from yet authorises nothing.
fn without_unused_checkpoint(events: &[JournalEvent]) -> &[JournalEvent] {
    match events.split_last() {
        Some((JournalEvent::RetryCheckpoint { .. }, rest)) => rest,
        _ => events,
    }
}

/// The rows before what ended a run: a stop, with the action or the retry timer
/// it gave up, or a step that failed by itself. No step replays those.
pub(super) fn settled_rows(events: &[JournalEvent]) -> &[JournalEvent] {
    let mut rows = without_unused_checkpoint(events);
    if let Some((JournalEvent::RunCancelled { .. } | JournalEvent::RunKilled { .. }, rest)) =
        rows.split_last()
    {
        rows = rest;
    }
    match rows {
        [rest @ .., JournalEvent::ActionAbandoned { .. }]
        | [
            rest @ ..,
            JournalEvent::StepStarted { .. },
            JournalEvent::RunFailedEvent { .. },
        ]
        | [
            rest @ ..,
            JournalEvent::StepStarted { .. },
            JournalEvent::StepFailed { .. },
            JournalEvent::RunFailedEvent { .. },
        ]
        | [
            rest @ ..,
            JournalEvent::ActionFailedEvent { .. },
            JournalEvent::RetryTimerScheduled { .. },
        ] => rest,
        _ => rows,
    }
}

fn latest_attempt(events: &[JournalEvent]) -> RuntimeResult<NonZeroU16> {
    events
        .iter()
        .rev()
        .find_map(|event| match event {
            JournalEvent::StepStarted { attempt, .. } => NonZeroU16::new(*attempt),
            _ => None,
        })
        .ok_or_else(checkpoint_mismatch)
}

fn durable_checkpoint(
    run: RunId,
    events: &[JournalEvent],
    event: &JournalEvent,
) -> RuntimeResult<RunCheckpointV1> {
    let JournalEvent::RetryCheckpoint {
        run: durable_run,
        seq,
        attempt,
        step,
        payload_digest,
        payload,
    } = event
    else {
        return Err(checkpoint_mismatch());
    };
    let checkpoint = decode_durable_checkpoint(payload, payload_digest)?;
    let row = (*durable_run, *attempt, seq.get());
    let (claim, record) = checkpoint_record(events, run, row, &checkpoint);
    require_place(retry_recovery::checkpoint_place::belongs(claim, record))?;
    if checkpoint.retry_step != *step {
        return Err(checkpoint_mismatch());
    }
    Ok(checkpoint)
}

/// The counters a resumed attempt inherits must follow from the same rows.
fn validate_accounting(
    rows: &[JournalEvent],
    checkpoint: &RunCheckpointV1,
    origin: Option<u64>,
) -> RuntimeResult<()> {
    let collect = crate::primitives::collect::CollectStates::from_checkpoint_v1(
        checkpoint.collect_states.clone(),
    )
    .map_err(|_| checkpoint_mismatch())?;
    if checkpoint.run_started_millis != origin
        || checkpoint.journal_bytes_written != crate::recovery::recover_journal_bytes_written(rows)?
        || collect != Runtime::hydrate_recovered_collect_states(rows)?
    {
        return Err(checkpoint_mismatch());
    }
    Ok(())
}

fn rewind_point(
    attempt: u16,
    step: vb_core::StepIdx,
    checkpoint: RunCheckpointV1,
) -> RetryRewindPoint {
    RetryRewindPoint {
        attempt,
        step,
        frame: checkpoint.frame,
        store: checkpoint.value_store,
        action_attempts: checkpoint.action_attempts,
    }
}

fn checkpoint_mismatch() -> RuntimeError {
    RuntimeError::RecoveryCannotResume {
        reason: String::from("retry_checkpoint_mismatch"),
    }
}
