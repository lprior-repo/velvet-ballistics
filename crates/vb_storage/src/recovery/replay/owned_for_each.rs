#![forbid(unsafe_code)]

use vb_core::frame::StepState;
use vb_core::value_store::ValueStoreCheckpointV1;
use vb_core::{
    CompiledNodeKind as K, CompiledWorkflow, RunFrame, SlotIdx, SlotValue, StepIdx, Taint,
};

use super::owned_for_each_summary::{pending_actions, summary};
use crate::JournalEvent;
use crate::recovery::complete_scalar::RetryRewindPoint;
use crate::recovery::complete_scalar::driver;
use crate::recovery::complete_scalar::driver::OwnedCollectReplaySnapshot;
use crate::recovery::complete_scalar::{TraceReplayInput, TraceReplayMode};
use crate::recovery::types::{
    RecoveredPendingAction, RecoveredSlotEntry, RecoveredStepEntry, RecoveredStepState,
    RecoveryError, RecoveryFrameSeed, RecoveryFrameSeedProduct, RecoveryResult,
    RecoveryRuntimeSummary, UnsupportedRecoveryState,
};

#[path = "owned_for_each/owned_eligibility.rs"]
mod owned_eligibility;
#[path = "owned_for_each/supported_route.rs"]
mod supported_route;

#[derive(Debug)]
pub struct OwnedForEachReplay {
    pub product: RecoveryFrameSeedProduct,
    pub frame: RunFrame,
    pub store: ValueStoreCheckpointV1,
}

#[derive(Debug)]
pub struct OwnedForEachReplayWithCollectSnapshots {
    pub replay: OwnedForEachReplay,
    pub collect_snapshots: Vec<OwnedCollectReplaySnapshot>,
}

#[must_use]
pub fn is_owned_for_each_contract(plan: &CompiledWorkflow) -> bool {
    eligibility(plan)
        .is_some_and(|controls| controls || supported_route::has_computed_composites(plan))
}

#[must_use]
pub fn is_owned_input_replay_contract(
    plan: &CompiledWorkflow,
    initial_inputs: &[(SlotIdx, SlotValue, Taint)],
    store_checkpoint: Option<&ValueStoreCheckpointV1>,
) -> bool {
    eligibility(plan) == Some(false)
        && retained_handles_require_store(initial_inputs)
        && store_checkpoint.is_some()
}

pub fn replay_owned_for_each(
    events: &[JournalEvent],
    plan: &CompiledWorkflow,
    initial_inputs: &[(SlotIdx, SlotValue, Taint)],
    store_checkpoint: Option<&ValueStoreCheckpointV1>,
) -> RecoveryResult<Option<OwnedForEachReplay>> {
    replay_owned_for_each_with_collect_snapshots(events, plan, initial_inputs, store_checkpoint)
        .map(|replay| replay.map(|evidence| evidence.replay))
}

pub fn replay_owned_for_each_with_collect_snapshots(
    events: &[JournalEvent],
    plan: &CompiledWorkflow,
    initial_inputs: &[(SlotIdx, SlotValue, Taint)],
    store_checkpoint: Option<&ValueStoreCheckpointV1>,
) -> RecoveryResult<Option<OwnedForEachReplayWithCollectSnapshots>> {
    if !can_replay_owned_trace(events, plan, initial_inputs, store_checkpoint) {
        return Ok(None);
    }
    let replayed = replay_owned_evidence(events, plan, initial_inputs, store_checkpoint);
    if only_replay_recovers(events, plan, initial_inputs, store_checkpoint) {
        return replayed.map(Some);
    }
    // Older journals carry rows the replay refuses. The summary still recovers those.
    Ok(replayed.ok())
}

fn replay_owned_evidence(
    events: &[JournalEvent],
    plan: &CompiledWorkflow,
    initial_inputs: &[(SlotIdx, SlotValue, Taint)],
    store_checkpoint: Option<&ValueStoreCheckpointV1>,
) -> RecoveryResult<OwnedForEachReplayWithCollectSnapshots> {
    let (frame, store, collect_snapshots) =
        replay_owned_trace(events, plan, initial_inputs, store_checkpoint, &[])?;
    let product = seed_from_frame(events, plan, &frame)?;
    Ok(replay_evidence(product, frame, store, collect_snapshots))
}

fn only_replay_recovers(
    events: &[JournalEvent],
    plan: &CompiledWorkflow,
    initial_inputs: &[(SlotIdx, SlotValue, Taint)],
    store_checkpoint: Option<&ValueStoreCheckpointV1>,
) -> bool {
    is_owned_for_each_contract(plan)
        || is_owned_input_replay_contract(plan, initial_inputs, store_checkpoint)
        || supported_route::has_selected_immediate_retry(events, plan)
}

/// Replays a run that stopped between two steps, in a plan without loops.
///
/// One tick may end after any step, and then no boundary row names the next
/// one. Only the plan does. Returns nothing for a history that replay refuses:
/// the summary judges it.
#[must_use]
pub fn replay_between_steps(
    events: &[JournalEvent],
    plan: &CompiledWorkflow,
    initial_inputs: &[(SlotIdx, SlotValue, Taint)],
    store_checkpoint: Option<&ValueStoreCheckpointV1>,
) -> Option<OwnedForEachReplayWithCollectSnapshots> {
    let replayable = eligibility(plan) == Some(false)
        && ends_between_steps(events)
        && replays_rows(events, plan, initial_inputs, store_checkpoint);
    if !replayable {
        return None;
    }
    replay_retried_run(events, plan, initial_inputs, store_checkpoint, &[]).ok()
}

/// Whether the last row that changes the run settles a step.
fn ends_between_steps(events: &[JournalEvent]) -> bool {
    use crate::recovery::complete_scalar::keeps_position;
    let last = events.iter().rev().find(|event| !keeps_position(event));
    matches!(
        last,
        Some(JournalEvent::StepSucceeded { .. } | JournalEvent::StepFailed { .. })
    )
}

/// Replays a run that an operator retried. Each retry checkpoint that a later
/// attempt starts from needs its rewind point, in journal order.
pub fn replay_retried_run(
    events: &[JournalEvent],
    plan: &CompiledWorkflow,
    initial_inputs: &[(SlotIdx, SlotValue, Taint)],
    store_checkpoint: Option<&ValueStoreCheckpointV1>,
    rewind_points: &[RetryRewindPoint],
) -> RecoveryResult<OwnedForEachReplayWithCollectSnapshots> {
    let (frame, store, collect_snapshots) = replay_owned_trace(
        events,
        plan,
        initial_inputs,
        store_checkpoint,
        rewind_points,
    )?;
    let product = seed_from_frame(events, plan, &frame)?;
    Ok(replay_evidence(product, frame, store, collect_snapshots))
}

fn can_replay_owned_trace(
    events: &[JournalEvent],
    plan: &CompiledWorkflow,
    initial_inputs: &[(SlotIdx, SlotValue, Taint)],
    store_checkpoint: Option<&ValueStoreCheckpointV1>,
) -> bool {
    let routed = supported_route::routed_a_failure(events) && eligibility(plan).is_some();
    let mandatory = !routed && only_replay_recovers(events, plan, initial_inputs, store_checkpoint);
    owned_eligibility::selected(routed, mandatory)
        && replays_rows(events, plan, initial_inputs, store_checkpoint)
}

fn replays_rows(
    events: &[JournalEvent],
    plan: &CompiledWorkflow,
    initial_inputs: &[(SlotIdx, SlotValue, Taint)],
    store_checkpoint: Option<&ValueStoreCheckpointV1>,
) -> bool {
    !events
        .iter()
        .any(super::owned_for_each_summary::unsupported_replay_event)
        && !(store_checkpoint.is_none()
            && supported_route::retained_roots_need_checkpoint(plan, initial_inputs))
}

fn replay_owned_trace(
    events: &[JournalEvent],
    plan: &CompiledWorkflow,
    initial_inputs: &[(SlotIdx, SlotValue, Taint)],
    store_checkpoint: Option<&ValueStoreCheckpointV1>,
    rewind_points: &[RetryRewindPoint],
) -> RecoveryResult<(
    RunFrame,
    vb_core::ValueStore,
    Vec<OwnedCollectReplaySnapshot>,
)> {
    driver::replay_with_inputs_and_store_and_collect_snapshots(
        events,
        plan,
        &TraceReplayInput {
            initial_inputs,
            store_checkpoint,
            rewind_points,
            mode: TraceReplayMode::OwnedArena,
        },
    )
}

fn replay_evidence(
    product: RecoveryFrameSeedProduct,
    frame: RunFrame,
    store: vb_core::ValueStore,
    collect_snapshots: Vec<OwnedCollectReplaySnapshot>,
) -> OwnedForEachReplayWithCollectSnapshots {
    OwnedForEachReplayWithCollectSnapshots {
        replay: OwnedForEachReplay {
            product,
            frame,
            store: store.checkpoint_v1(),
        },
        collect_snapshots,
    }
}

fn retained_handles_require_store(initial_inputs: &[(SlotIdx, SlotValue, Taint)]) -> bool {
    initial_inputs.iter().any(|(_, value, _)| {
        owned_eligibility::needs_store(
            matches!(value, SlotValue::Symbol(_)),
            matches!(value, SlotValue::List(_)),
            matches!(value, SlotValue::Object(_)),
            matches!(value, SlotValue::Blob(_)),
        )
    })
}

fn eligibility(plan: &CompiledWorkflow) -> Option<bool> {
    (0..plan.node_count()).try_fold(false, |saw_control, raw| {
        let node = plan.node(StepIdx::new(raw))?;
        let valid_route = supported_route::supports(node);
        let kind = if valid_route && !saw_control {
            owned_node_kind(&node.kind)
        } else {
            None
        };
        owned_eligibility::advance(saw_control, valid_route, kind)
    })
}

fn owned_node_kind(kind: &K) -> Option<bool> {
    match kind {
        K::ForEachConcurrentStart { .. }
        | K::ConcurrentLaneEnd { .. }
        | K::ConcurrentGroupJoin { .. }
        | K::ForEachStart { .. }
        | K::ForEachNext { .. }
        | K::ForEachJoin { .. }
        | K::ReduceStart { .. }
        | K::ReduceNext { .. }
        | K::ReduceFinish { .. }
        | K::TogetherStart { .. }
        | K::TogetherBranch { .. }
        | K::TogetherJoin { .. }
        | K::RepeatStart { .. }
        | K::RepeatAttempt { .. }
        | K::RepeatCheck { .. }
        | K::RepeatFinish { .. }
        | K::CollectStart { .. }
        | K::CollectPage { .. }
        | K::CollectNext { .. }
        | K::CollectFinish { .. } => Some(true),
        K::Ask { .. }
        | K::AskResume { .. }
        | K::Do { .. }
        | K::WaitUntil { .. }
        | K::WaitEvent { .. }
        | K::Nop
        | K::SetConst { .. }
        | K::Copy { .. }
        | K::EvalExpr { .. }
        | K::BuildObject { .. }
        | K::BuildList { .. }
        | K::Choose { .. }
        | K::ChooseSlot { .. }
        | K::Jump { .. }
        | K::Finish { .. } => Some(false),
        _ => None,
    }
}

fn seed_from_frame(
    events: &[JournalEvent],
    plan: &CompiledWorkflow,
    frame: &RunFrame,
) -> RecoveryResult<RecoveryFrameSeedProduct> {
    replayed_seed(plan, frame, summary(events), pending_actions(events))
}

/// What a replay that ended in this frame says about its run.
pub fn replayed_seed(
    plan: &CompiledWorkflow,
    frame: &RunFrame,
    summary: RecoveryRuntimeSummary,
    pending_actions: Vec<RecoveredPendingAction>,
) -> RecoveryResult<RecoveryFrameSeedProduct> {
    let steps = recovered_steps(plan, frame)?;
    let slots = recovered_slots(frame)?;
    Ok(RecoveryFrameSeedProduct::from_seed(RecoveryFrameSeed {
        summary,
        first_step: plan.entry(),
        step_count: plan.node_count(),
        slot_count: plan.slot_count(),
        pc: frame.pc(),
        steps,
        slots,
        pending_actions,
        unsupported: UnsupportedRecoveryState::SUPPORTED,
    }))
}

fn recovered_steps(
    plan: &CompiledWorkflow,
    frame: &RunFrame,
) -> RecoveryResult<Vec<RecoveredStepEntry>> {
    let recovered: RecoveryResult<Vec<Option<RecoveredStepEntry>>> = (0..plan.node_count())
        .map(|raw| recovered_step(StepIdx::new(raw), frame))
        .collect();
    Ok(recovered?.into_iter().flatten().collect())
}

fn recovered_step(step: StepIdx, frame: &RunFrame) -> RecoveryResult<Option<RecoveredStepEntry>> {
    let state = frame
        .step_state(step)
        .map_err(|error| RecoveryError::ReplayDivergence {
            step,
            detail: format!("for_each replay state: {error}"),
        })?;
    let recovered = match state {
        StepState::Pending => return Ok(None),
        StepState::Running => RecoveredStepState::Running,
        StepState::Succeeded => RecoveredStepState::Succeeded,
        StepState::Failed => RecoveredStepState::Failed,
        StepState::Waiting => RecoveredStepState::Waiting,
        StepState::Asking => RecoveredStepState::Asking,
        StepState::Skipped | StepState::Cancelled => {
            return Err(unsupported_step_state(step));
        }
        _ => return Err(unknown_step_state(step)),
    };
    Ok(Some(RecoveredStepEntry {
        step,
        state: recovered,
    }))
}

fn unsupported_step_state(step: StepIdx) -> RecoveryError {
    RecoveryError::ReplayDivergence {
        step,
        detail: String::from("unsupported for_each replay step state"),
    }
}

fn unknown_step_state(step: StepIdx) -> RecoveryError {
    RecoveryError::ReplayDivergence {
        step,
        detail: String::from("unknown for_each replay step state"),
    }
}

fn recovered_slots(frame: &RunFrame) -> RecoveryResult<Vec<RecoveredSlotEntry>> {
    frame
        .initialized_slots()
        .map_err(|error| RecoveryError::ReplayDivergence {
            step: frame.pc(),
            detail: format!("for_each replay slots: {error}"),
        })
        .map(|slots| {
            slots
                .into_iter()
                .map(|(slot, value, taint)| RecoveredSlotEntry { slot, value, taint })
                .collect()
        })
}

#[cfg(test)]
#[path = "owned_for_each/eligibility_tests.rs"]
mod eligibility_tests;
