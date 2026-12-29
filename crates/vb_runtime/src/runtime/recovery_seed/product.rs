use super::super::*;
use crate::recovery::{ResumableRecoveryParts, RuntimeRecoveryProduct};
use crate::runtime::RecoveredSeedProductContext;

pub(super) struct RecoveredResumableComponents {
    frame: vb_core::RunFrame,
    collect_states: crate::primitives::collect::CollectStates,
    open_gates: Vec<crate::shard::types::OpenGate>,
    bound_open_gates: Vec<crate::shard::types::BoundOpenGate>,
}

struct RecoveredAccounting {
    action_attempts: Box<[u16]>,
    journal_bytes_written: u64,
    issued: crate::shard::Issued,
    tenant: Option<vb_core::ids::TenantId>,
    fencing_token: u64,
}

struct ResumableAuthority {
    run: vb_core::RunId,
    boundary: crate::recovery::RecoveredRunBoundary,
    run_attempt: std::num::NonZeroU16,
    summary: vb_storage::recovery::RecoveryRuntimeSummary,
    artifact_digest: vb_core::WorkflowDigest,
    workflow_digest: vb_core::WorkflowDigest,
    next_seq: vb_storage::EventSeq,
    admission: crate::admission::RunAdmission,
    run_started_millis: Option<u64>,
}

struct ResumablePayload {
    accounting: RecoveredAccounting,
    restored_store: Option<vb_core::value_store::ValueStoreCheckpointV1>,
    authority: ResumableAuthority,
}

pub(super) fn replay_store(
    context: &RecoveredSeedProductContext,
) -> RuntimeResult<Option<vb_core::value_store::ValueStore>> {
    context
        .recovered_store
        .clone()
        .map(vb_core::value_store::ValueStore::from_checkpoint_v1)
        .transpose()
        .map_err(|error| RuntimeError::Recovery {
            error: format!("recovered value store invalid: {error}"),
        })
}

pub(super) fn nonresumable_product(
    context: &RecoveredSeedProductContext,
    retained_inputs: &crate::recovery::RecoveredRetainedInputs,
    store: Option<&vb_core::value_store::ValueStore>,
) -> Option<RuntimeRecoveryProduct> {
    let summary = context.seed.summary();
    let cannot_resume = crate::recovery::classify_full_recovery_resume(
        context.seed.seed(),
        context.boundary,
        retained_inputs.initial_inputs(),
        store,
    );
    if !cannot_resume.is_resumable() {
        return Some(RuntimeRecoveryProduct::cannot_resume(
            summary,
            cannot_resume,
        ));
    }
    context.rows.ending.is_over()
        .then(|| RuntimeRecoveryProduct::cannot_resume_terminal(summary))
}

// Summary replay records the greatest observed step, not the next PC.
// A lifecycle marker after a success does not authorize another start.
// Full replay can prove a continuation (including loop reentry) independently.
pub(super) fn missing_step_successor(context: &RecoveredSeedProductContext) -> bool {
    let seed = context.seed.seed();
    context.complete_frame.is_none()
        && context.boundary.kind() == crate::recovery::RecoveredRunBoundaryKind::None
        && seed.steps.iter().any(|entry| {
            entry.step == seed.pc && entry.state == vb_storage::recovery::RecoveredStepState::Succeeded
        })
        && context.prefix.events.iter().rev().any(|event| {
            matches!(event, vb_storage::JournalEvent::StepSucceeded { step, .. } if *step == seed.pc)
        })
}

pub(super) fn resumable_components(
    context: &mut RecoveredSeedProductContext,
    retained_inputs: &crate::recovery::RecoveredRetainedInputs,
    store: Option<&vb_core::value_store::ValueStore>,
) -> RuntimeResult<RecoveredResumableComponents> {
    let frame = match context.complete_frame.take() {
        Some(frame) => frame,
        None => summary_frame(context, retained_inputs, store)?,
    };
    let collect_states = context.rows.collect.states()?.clone();
    let open_gates = context.rows.gates.open()?;
    let bound_open_gates = context.rows.bound_gates.open()?;
    Ok(RecoveredResumableComponents {
        frame,
        collect_states,
        open_gates,
        bound_open_gates,
    })
}

// The summary seed carries no counters. Restore the ones the journal proves.
fn summary_frame(
    context: &RecoveredSeedProductContext,
    retained_inputs: &crate::recovery::RecoveredRetainedInputs,
    store: Option<&vb_core::value_store::ValueStore>,
) -> RuntimeResult<vb_core::RunFrame> {
    let mut frame = crate::recovery::hydrate_frame_for_full_recovery_with_inputs(
        context.seed.seed(),
        context.boundary,
        retained_inputs.initial_inputs().to_vec(),
        store,
    )?;
    context
        .summary_counters
        .ok_or(RuntimeError::InvalidRecoveryHydration)?
        .apply(&mut frame)?;
    Ok(frame)
}

fn recovered_accounting(
    context: &RecoveredSeedProductContext,
    frame_step_count: u16,
) -> RuntimeResult<RecoveredAccounting> {
    Ok(RecoveredAccounting {
        action_attempts: context.rows.action_attempts.of(frame_step_count),
        journal_bytes_written: context.rows.bytes.total()?,
        issued: context.rows.issued.count(),
        tenant: context.rows.tenant.tenant(),
        fencing_token: context.rows.token.token(),
    })
}

pub(super) fn resumable_parts(
    context: RecoveredSeedProductContext,
    retained_inputs: &crate::recovery::RecoveredRetainedInputs,
    components: RecoveredResumableComponents,
) -> RuntimeResult<crate::recovery::ResumableRecoveryParts> {
    let payload = resumable_payload(&context, retained_inputs, components.frame.step_count())?;
    Ok(payload.into_parts(components))
}

impl ResumablePayload {
    fn into_parts(self, components: RecoveredResumableComponents) -> ResumableRecoveryParts {
        ResumableRecoveryParts {
            run: self.authority.run,
            summary: self.authority.summary,
            frame: components.frame,
            artifact_digest: self.authority.artifact_digest,
            workflow_digest: self.authority.workflow_digest,
            next_seq: self.authority.next_seq,
            collect_states: components.collect_states,
            boundary: self.authority.boundary,
            retry_checkpoint: None,
            open_gates: components.open_gates,
            bound_open_gates: components.bound_open_gates,
            admission: self.authority.admission,
            run_started_millis: self.authority.run_started_millis,
            run_attempt: self.authority.run_attempt,
            recovered_action_attempts: Some(self.accounting.action_attempts),
            recovered_journal_bytes_written: Some(self.accounting.journal_bytes_written),
            recovered_issued: self.accounting.issued,
            recovered_tenant: self.accounting.tenant,
            recovered_fencing_token: Some(self.accounting.fencing_token),
            restored_store: self.restored_store,
        }
    }
}

fn resumable_payload(
    context: &RecoveredSeedProductContext,
    retained_inputs: &crate::recovery::RecoveredRetainedInputs,
    frame_step_count: u16,
) -> RuntimeResult<ResumablePayload> {
    Ok(ResumablePayload {
        accounting: recovered_accounting(context, frame_step_count)?,
        restored_store: restored_store(context, retained_inputs),
        authority: resumable_authority(context),
    })
}

fn resumable_authority(context: &RecoveredSeedProductContext) -> ResumableAuthority {
    ResumableAuthority {
        run: context.run,
        boundary: context.boundary,
        run_attempt: context.run_attempt,
        summary: context.seed.summary(),
        artifact_digest: context.prefix.admission.artifact_digest(),
        workflow_digest: context.prefix.workflow_digest,
        next_seq: context.prefix.next_seq,
        admission: context.prefix.admission.clone(),
        run_started_millis: context.prefix.run_started_millis,
    }
}

fn restored_store(
    context: &RecoveredSeedProductContext,
    retained_inputs: &crate::recovery::RecoveredRetainedInputs,
) -> Option<vb_core::value_store::ValueStoreCheckpointV1> {
    context
        .recovered_store
        .clone()
        .or_else(|| retained_inputs.store_checkpoint())
}
