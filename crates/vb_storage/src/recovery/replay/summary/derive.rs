#![forbid(unsafe_code)]

use vb_core::{
    CompiledWorkflow, RunId, SlotIdx, SlotValue, StepIdx, Taint, ValueStore, WorkflowDigest,
};

use crate::JournalEvent;
use crate::recovery::types::{
    RecoveredRunAdmission, RecoveryError, RecoveryFrameSeed, RecoveryFrameSeedProduct,
    RecoveryResult, UnsupportedRecoveryState,
};

use super::accumulator::FrameSeedAccumulator;
use super::derive_entries::{dimension_count, recovered_pending_actions, recovered_steps};
use super::hydrate::{InitialReplayState, RecoveredSlots, SuspensionReceipts};

pub struct RecoveryFrameSeedBuilder<'a> {
    workflow: Option<&'a CompiledWorkflow>,
    initial: InitialReplayState<'a>,
}

impl<'a> RecoveryFrameSeedBuilder<'a> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            workflow: None,
            initial: InitialReplayState {
                inputs: &[],
                store: None,
            },
        }
    }

    #[must_use]
    pub const fn with_workflow(mut self, workflow: &'a CompiledWorkflow) -> Self {
        self.workflow = Some(workflow);
        self
    }

    /// Supply inputs and their arena after checking the retained-input record
    /// against the run admission and compiled workflow.
    #[must_use]
    pub const fn with_verified_inputs(
        mut self,
        inputs: &'a [(SlotIdx, SlotValue, Taint)],
        store: Option<&'a ValueStore>,
    ) -> Self {
        self.initial = InitialReplayState { inputs, store };
        self
    }

    pub fn build(&self, events: &[JournalEvent]) -> RecoveryResult<RecoveryFrameSeed> {
        if let Some(workflow) = self.workflow {
            reject_workflow_digest_mismatch(events, workflow.digest())?;
        }
        recover_runtime_frame_seed_from_events_inner(events, self.workflow, self.initial)
    }
}

impl Default for RecoveryFrameSeedBuilder<'_> {
    fn default() -> Self {
        Self::new()
    }
}

pub fn recover_runtime_frame_seed_from_events(
    events: &[JournalEvent],
) -> RecoveryResult<RecoveryFrameSeedProduct> {
    recover_raw_runtime_frame_seed_from_events(events).map(RecoveryFrameSeedProduct::from_seed)
}

pub fn recover_raw_runtime_frame_seed_from_events(
    events: &[JournalEvent],
) -> RecoveryResult<RecoveryFrameSeed> {
    RecoveryFrameSeedBuilder::new().build(events)
}

pub fn recover_runtime_frame_seed_from_events_with_workflow(
    events: &[JournalEvent],
    workflow: &CompiledWorkflow,
) -> RecoveryResult<RecoveryFrameSeedProduct> {
    reject_workflow_digest_mismatch(events, workflow.digest())?;
    if let Some(replayed) =
        crate::recovery::complete_scalar::replay_complete_scalar(events, workflow)?
    {
        return Ok(replayed.seed().clone());
    }
    recover_raw_runtime_frame_seed_from_events_with_workflow(events, workflow)
        .map(RecoveryFrameSeedProduct::from_seed)
}

pub fn recover_raw_runtime_frame_seed_from_events_with_workflow(
    events: &[JournalEvent],
    workflow: &CompiledWorkflow,
) -> RecoveryResult<RecoveryFrameSeed> {
    RecoveryFrameSeedBuilder::new()
        .with_workflow(workflow)
        .build(events)
}

#[must_use]
pub fn recover_run_admission_from_events(events: &[JournalEvent]) -> Option<RecoveredRunAdmission> {
    events.iter().rev().find_map(|event| match event {
        JournalEvent::RunAdmission {
            run,
            artifact_digest,
            input_digest,
            policy_pin,
            granted_capabilities,
            policy,
            ..
        } => Some(RecoveredRunAdmission {
            input_digest: *input_digest,
            policy_pin: *policy_pin,
            artifact_digest: *artifact_digest,
            run_id: *run,
            granted_capabilities: granted_capabilities.clone(),
            policy: *policy,
            budget: None,
        }),
        JournalEvent::RunAdmissionBudget {
            run,
            artifact_digest,
            input_digest,
            policy_pin,
            granted_capabilities,
            policy,
            budget,
            ..
        } => Some(RecoveredRunAdmission {
            input_digest: *input_digest,
            policy_pin: *policy_pin,
            artifact_digest: *artifact_digest,
            run_id: *run,
            granted_capabilities: granted_capabilities.clone(),
            policy: *policy,
            budget: Some(*budget),
        }),
        _ => None,
    })
}

pub(crate) fn reject_workflow_digest_mismatch(
    events: &[JournalEvent],
    expected: WorkflowDigest,
) -> RecoveryResult<()> {
    for event in events {
        if let JournalEvent::RunAccepted { workflow, .. } = event {
            return if *workflow == expected {
                Ok(())
            } else {
                Err(RecoveryError::CompiledIrDigestMismatch {
                    expected,
                    found: *workflow,
                })
            };
        }
    }
    Err(RecoveryError::ReplayDivergence {
        step: StepIdx::ZERO,
        detail: String::from("RunAccepted evidence missing"),
    })
}

fn recover_runtime_frame_seed_from_events_inner(
    events: &[JournalEvent],
    workflow: Option<&CompiledWorkflow>,
    initial: InitialReplayState<'_>,
) -> RecoveryResult<RecoveryFrameSeed> {
    let first = events
        .first()
        .ok_or(RecoveryError::NoRecoveryData { run: RunId::new(0) })?;
    let run = first.run_id();
    let receipts = workflow.map(|plan| SuspensionReceipts::from_events(events, plan));
    let accumulator =
        recover_frame_seed_accumulator(events, run, first.seq(), receipts.as_ref(), None)?;
    build_recovery_frame_seed(accumulator, workflow, receipts.unwrap_or_default(), initial)
}

pub fn recover_checkpoint_prefix_summary(
    events: &[JournalEvent],
    workflow: &CompiledWorkflow,
) -> RecoveryResult<crate::recovery::RecoveryRuntimeSummary> {
    reject_workflow_digest_mismatch(events, workflow.digest())?;
    let first = events
        .first()
        .ok_or(RecoveryError::NoRecoveryData { run: RunId::new(0) })?;
    let acc =
        recover_frame_seed_accumulator(events, first.run_id(), first.seq(), None, Some(workflow))?;
    dimension_count(acc.max_step_idx, acc.run)?;
    dimension_count(acc.max_slot_idx, acc.run)?;
    Ok(acc.summary)
}

fn recover_frame_seed_accumulator(
    events: &[JournalEvent],
    run: RunId,
    first_seq: crate::EventSeq,
    receipts: Option<&SuspensionReceipts>,
    workflow: Option<&CompiledWorkflow>,
) -> RecoveryResult<FrameSeedAccumulator> {
    events.iter().enumerate().try_fold(
        FrameSeedAccumulator::new(run, first_seq, receipts.is_some()),
        |mut accumulator, (i, event)| {
            let (prefix, _) = events.split_at(i);
            accumulator
                .action_tracker
                .observe_new_invocation(prefix, event, workflow);
            accumulator.apply(event, receipts)
        },
    )
}

fn build_recovery_frame_seed(
    mut accumulator: FrameSeedAccumulator,
    workflow: Option<&CompiledWorkflow>,
    mut receipts: SuspensionReceipts,
    initial: InitialReplayState<'_>,
) -> RecoveryResult<RecoveryFrameSeed> {
    let run = accumulator.run;
    let observed_step_count = dimension_count(accumulator.max_step_idx, run)?;
    let observed_slot_count = dimension_count(accumulator.max_slot_idx, run)?;
    let step_count = workflow.map_or(observed_step_count, |value| {
        observed_step_count.max(value.node_count())
    });
    let slot_count = workflow.map_or(observed_slot_count, |value| {
        observed_slot_count.max(value.slot_count())
    });
    let first_step = accumulator.first_step();
    if let (Some(plan), Some(_)) = (workflow, accumulator.last_succeeded_step) {
        reject_unbound_retry_policy(plan)?;
    }
    let slots = super::hydrate::recover_slots(&mut accumulator, workflow, &mut receipts, initial)?;
    let unsupported = seed_unsupported_state(&accumulator, &slots);
    let steps = recovered_steps(accumulator.step_states);
    let pending_actions = recovered_pending_actions(accumulator.pending_actions);

    Ok(RecoveryFrameSeed {
        summary: accumulator.summary,
        first_step,
        step_count,
        slot_count,
        pc: accumulator.pc,
        steps,
        slots: slots.entries,
        pending_actions,
        unsupported,
    })
}

fn seed_unsupported_state(
    accumulator: &FrameSeedAccumulator,
    slots: &RecoveredSlots,
) -> UnsupportedRecoveryState {
    let slot_evidence_seen =
        accumulator.summary.slots_written > 0 || accumulator.summary.steps_succeeded > 0;
    let slot_values_unsupported =
        accumulator.missing_slot_values || (slot_evidence_seen && !slots.fully_supported);
    [
        if slot_values_unsupported {
            UnsupportedRecoveryState::slot_values_unsupported()
        } else {
            UnsupportedRecoveryState::SUPPORTED
        },
        if accumulator.event_slot_taint_unsupported {
            UnsupportedRecoveryState::event_slot_taint_unsupported()
        } else {
            UnsupportedRecoveryState::SUPPORTED
        },
        if accumulator.pending_actions.is_empty() {
            UnsupportedRecoveryState::SUPPORTED
        } else {
            UnsupportedRecoveryState::pending_actions_unsupported()
        },
    ]
    .into_iter()
    .fold(
        UnsupportedRecoveryState::SUPPORTED,
        UnsupportedRecoveryState::union,
    )
}

fn reject_unbound_retry_policy(plan: &CompiledWorkflow) -> RecoveryResult<()> {
    for raw in 0..plan.node_count() {
        let node = plan
            .node(StepIdx::new(raw))
            .ok_or(RecoveryError::ReplayDivergence {
                step: StepIdx::new(raw),
                detail: String::from("compiled recovery node missing"),
            })?;
        if matches!(node.kind, vb_core::CompiledNodeKind::RetryCheck { .. }) {
            return Err(RecoveryError::ReplayDivergence {
                step: node.id,
                detail: String::from("retry policy unavailable for deterministic recovery"),
            });
        }
    }
    Ok(())
}
