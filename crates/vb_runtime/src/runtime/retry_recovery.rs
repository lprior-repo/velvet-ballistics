use super::*;
use crate::recovery::{
    RecoveredFrameCounters, RecoveredRetryTimer, RecoveredRunBoundary, ResumableRecoveryParts,
};
use crate::run_checkpoint::RunCheckpointV1;
use vb_storage::{JournalEvent, retry_timer::RetryTimerV1};
#[path = "retry_recovery/checkpoint_place.rs"]
pub(super) mod checkpoint_place;
#[path = "retry_recovery/timer_kernel.rs"]
mod timer_kernel;
#[path = "retry_recovery/timer_rows.rs"]
mod timer_rows;
#[path = "retry_recovery/validation.rs"]
mod validation;
use timer_rows::{OpenTimer, TimerProof, TimerRow};
pub(super) use timer_rows::{RetryTimerRows, StoredRetryTimer};
use validation::{retry_action_boundary, validate_checkpoint_admission};

fn invalid(reason: &str) -> RuntimeError {
    RuntimeError::Recovery {
        error: format!("retry timer: {reason}"),
    }
}

/// What a checkpoint in the rows of a run must agree with.
struct CheckpointFacts<'a> {
    run: &'a RunFacts<'a>,
    /// The tenant has a row of its own, and only the checkpoint holds both.
    tenant: Option<vb_core::ids::TenantId>,
}

/// Binds an operator retry checkpoint to the plan and the admission of its run.
pub(super) fn validate_operator_checkpoint(
    checkpoint: &RunCheckpointV1,
    facts: &RunFacts<'_>,
    tenant: Option<vb_core::ids::TenantId>,
) -> RuntimeResult<()> {
    checkpoint
        .validate_against(
            &facts.recovered.workflow,
            facts.admission.artifact_digest(),
            &facts.recovered.artifact.action_contracts,
        )
        .map_err(|error| RuntimeError::Recovery {
            error: format!("retry checkpoint: {error}"),
        })?;
    let admission = checkpoint
        .admission
        .as_ref()
        .ok_or_else(|| invalid("admission missing"))?;
    validate_checkpoint_admission(admission, &CheckpointFacts { run: facts, tenant })
}

pub(super) enum TimerRecovery {
    NoBoundary,
    LaterInvocation(vb_core::ActionTicket),
    Product(crate::recovery::RuntimeRecoveryProduct),
}

struct RetryTimerRestoredState {
    checkpoint: RunCheckpointV1,
    frame: vb_core::RunFrame,
    collect_states: crate::primitives::collect::CollectStates,
    open_gates: Vec<crate::shard::types::OpenGate>,
    bound_open_gates: Vec<crate::shard::types::BoundOpenGate>,
}

#[derive(Clone, Copy)]
struct RetryTimerSchedule<'a> {
    step: vb_core::StepIdx,
    timer: &'a RetryTimerV1,
}

struct RetryTimerProductContext<'a> {
    run: RunId,
    prefix: &'a RecoveryPrefixEvidence,
    rows: &'a RunRows,
    boundary: RecoveredRunBoundary,
    restored: RetryTimerRestoredState,
    summary: vb_storage::recovery::RecoveryRuntimeSummary,
}

impl Runtime {
    pub(super) fn retry_timer_recovery_product(
        &self,
        run: RunId,
        prefix: &RecoveryPrefixEvidence,
        rows: &RunRows,
        recovered: &RecoveryArtifactWorkflow,
    ) -> RuntimeResult<TimerRecovery> {
        let Some(TimerRow { failed, proof }) = &rows.timer.timer else {
            return Ok(TimerRecovery::NoBoundary);
        };
        let open = match proof {
            TimerProof::Refused(refusal) => return Err(refusal.clone()),
            TimerProof::Resolved => return rows.timer.behind_resolved(*failed),
            TimerProof::Open(open) => open,
        };
        self.open_timer_recovery(run, prefix, rows, recovered, open)
    }

    fn open_timer_recovery(
        &self,
        run: RunId,
        prefix: &RecoveryPrefixEvidence,
        rows: &RunRows,
        recovered: &RecoveryArtifactWorkflow,
        open: &OpenTimer,
    ) -> RuntimeResult<TimerRecovery> {
        let mut checkpoint = open.checkpoint.clone();
        let Some(boundary) = self.retry_timer_boundary(
            &rows.timer.rows,
            open.schedule(),
            recovered,
            &mut checkpoint,
        )?
        else {
            return Ok(TimerRecovery::NoBoundary);
        };
        if let Some(refusal) = Self::retry_accounting_refusal(prefix, rows, recovered, &checkpoint)?
        {
            return Ok(TimerRecovery::Product(refusal));
        }
        let place = (run, prefix, boundary);
        resumable_timer(place, rows, checkpoint, &recovered.workflow)
    }

    fn retry_accounting_refusal(
        prefix: &RecoveryPrefixEvidence,
        rows: &RunRows,
        recovered: &RecoveryArtifactWorkflow,
        checkpoint: &RunCheckpointV1,
    ) -> RuntimeResult<Option<crate::recovery::RuntimeRecoveryProduct>> {
        let counters = RecoveredFrameCounters::of(&rows.timer_charge, &recovered.workflow)?;
        if counters.is_some_and(|counters| counters.matches_checkpoint(&checkpoint.frame)) {
            return Ok(None);
        }
        Ok(Some(
            crate::recovery::RuntimeRecoveryProduct::cannot_resume_with_reason(
                retry_checkpoint_summary(prefix, rows, &recovered.workflow)?,
                "execution_accounting_unproven",
            ),
        ))
    }

    fn retry_timer_boundary(
        &self,
        tail: &[JournalEvent],
        schedule: RetryTimerSchedule<'_>,
        recovered: &RecoveryArtifactWorkflow,
        checkpoint: &mut RunCheckpointV1,
    ) -> RuntimeResult<Option<RecoveredRunBoundary>> {
        if tail.is_empty() {
            return Ok(Some(retry_timer_boundary(schedule)));
        }
        self.retry_action_timer_boundary(tail, schedule, recovered, checkpoint)
    }

    fn retry_action_timer_boundary(
        &self,
        tail: &[JournalEvent],
        schedule: RetryTimerSchedule<'_>,
        recovered: &RecoveryArtifactWorkflow,
        checkpoint: &mut RunCheckpointV1,
    ) -> RuntimeResult<Option<RecoveredRunBoundary>> {
        let Some((boundary, charge)) = retry_action_boundary(
            tail,
            schedule.timer,
            &recovered.workflow,
            &recovered.artifact.action_contracts,
        )?
        else {
            return Ok(None);
        };
        checkpoint.journal_bytes_written = checkpoint
            .journal_bytes_written
            .checked_add(charge)
            .ok_or_else(|| invalid("journal charge overflow"))?;
        self.validate_registered_recovery(&recovered.artifact, boundary)?;
        Ok(Some(boundary))
    }
}

fn retry_timer_boundary(schedule: RetryTimerSchedule<'_>) -> RecoveredRunBoundary {
    RecoveredRunBoundary::from_retry_timer(RecoveredRetryTimer {
        step: schedule.step,
        generation: schedule.timer.generation,
        deadline_unix_ms: schedule.timer.deadline_unix_ms,
        delay_ms: schedule
            .timer
            .deadline_unix_ms
            .saturating_sub(schedule.timer.scheduled_unix_ms),
        failed_ticket: schedule.timer.failed_ticket,
    })
}

fn retry_timer_state(
    rows: &RunRows,
    checkpoint: RunCheckpointV1,
) -> RuntimeResult<RetryTimerRestoredState> {
    let frame = vb_core::RunFrame::from_checkpoint_v1(checkpoint.frame.clone())
        .map_err(|_| invalid("checkpoint frame"))?;
    let collect_states = crate::primitives::collect::CollectStates::from_checkpoint_v1(
        checkpoint.collect_states.clone(),
    )
    .map_err(|_| invalid("checkpoint collect state"))?;
    let open_gates = rows.gates.open()?;
    let bound_open_gates = rows.bound_gates.open()?;
    if !open_gates.is_empty() || !bound_open_gates.is_empty() {
        return Err(invalid("timer conflicts with an open gate"));
    }
    Ok(RetryTimerRestoredState {
        checkpoint,
        frame,
        collect_states,
        open_gates,
        bound_open_gates,
    })
}

fn resumable_timer(
    (run, prefix, boundary): (RunId, &RecoveryPrefixEvidence, RecoveredRunBoundary),
    rows: &RunRows,
    checkpoint: RunCheckpointV1,
    workflow: &CompiledWorkflow,
) -> RuntimeResult<TimerRecovery> {
    let context = RetryTimerProductContext {
        run,
        prefix,
        rows,
        boundary,
        restored: retry_timer_state(rows, checkpoint)?,
        summary: retry_checkpoint_summary(prefix, rows, workflow)?,
    };
    let product = crate::recovery::ResumableRecoveryProduct::new(retry_timer_parts(context)?);
    Ok(TimerRecovery::Product(
        crate::recovery::RuntimeRecoveryProduct::resumable(product),
    ))
}

fn retry_timer_parts(
    context: RetryTimerProductContext<'_>,
) -> RuntimeResult<ResumableRecoveryParts> {
    Ok(ResumableRecoveryParts {
        run: context.run,
        summary: context.summary,
        frame: context.restored.frame,
        artifact_digest: context.prefix.admission.artifact_digest(),
        workflow_digest: context.prefix.workflow_digest,
        next_seq: context.prefix.next_seq,
        collect_states: context.restored.collect_states,
        boundary: context.boundary,
        run_attempt: context.restored.checkpoint.run_attempt,
        retry_checkpoint: Some(context.restored.checkpoint),
        restored_store: None,
        open_gates: context.restored.open_gates,
        bound_open_gates: context.restored.bound_open_gates,
        admission: context.prefix.admission.clone(),
        run_started_millis: context.prefix.run_started_millis,
        recovered_action_attempts: None,
        recovered_journal_bytes_written: Some(context.rows.bytes.total()?),
        recovered_issued: context.rows.issued.count(),
        recovered_tenant: context.rows.tenant.tenant(),
        recovered_fencing_token: Some(context.rows.token.token()),
    })
}

fn retry_checkpoint_summary(
    prefix: &RecoveryPrefixEvidence,
    rows: &RunRows,
    workflow: &CompiledWorkflow,
) -> RuntimeResult<vb_storage::recovery::RecoveryRuntimeSummary> {
    if prefix.timer_rows_replayed {
        return Ok(rows.counts.summary());
    }
    vb_storage::recovery::replay::summary::derive::recover_checkpoint_prefix_summary(
        &prefix.events,
        workflow,
    )
    .map_err(|error| RuntimeError::Recovery {
        error: error.to_string(),
    })
}

/// The rows before the failure that the latest retry timer waits on.
pub(super) fn rows_before_timer<'a>(
    prefix: &'a RecoveryPrefixEvidence,
    rows: &RunRows,
) -> Option<&'a [JournalEvent]> {
    let _counted = rows.timer.timer.as_ref()?;
    let timer = prefix
        .events
        .iter()
        .rposition(|event| matches!(event, JournalEvent::RetryTimerScheduled { .. }))?;
    prefix.events.get(..timer.checked_sub(1)?)
}
