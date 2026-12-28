#![forbid(unsafe_code)]

use super::{
    CompiledLoopRegion, CompiledNode, CompiledNodeKind as K, WorkflowError, WorkflowParts,
};
use crate::SlotIdx;

use super::concurrent_cursor::{contexts, same_context};
use super::concurrent_ownership::LaneOwner;

pub(super) fn validate(
    parts: &WorkflowParts,
    regions: &[Option<CompiledLoopRegion>],
) -> Result<(), WorkflowError> {
    let ctx = contexts(parts)?;
    if let Some(owners) = ctx.as_deref() {
        super::concurrent_lane_slots::validate(parts, owners)?;
    }
    for region in regions.iter().flatten() {
        let start =
            parts
                .nodes
                .get(region.start().as_usize())
                .ok_or(WorkflowError::StepOutOfBounds {
                    step: region.start(),
                })?;
        if !matches!(start.kind, K::ForEachStart { .. } | K::ReduceStart { .. }) {
            continue;
        }
        let Some(slot) = start.output.slot() else {
            continue;
        };
        validate_cursor(parts, region, slot, ctx.as_deref())?;
    }
    Ok(())
}

fn validate_cursor(
    parts: &WorkflowParts,
    region: &CompiledLoopRegion,
    slot: SlotIdx,
    contexts: Option<&[LaneOwner]>,
) -> Result<(), WorkflowError> {
    for node in &parts.nodes {
        if node.id < region.body() || node.id >= region.control() {
            continue;
        }
        if !same_context(contexts, region.start(), node.id)? {
            continue;
        }
        if node.routing.error.error_slot() == Some(slot) || writes_slot(parts, node, slot) {
            return Err(WorkflowError::LoopCursorForeignWrite {
                owner: region.start(),
                writer: node.id,
                slot,
            });
        }
    }
    Ok(())
}

fn writes_slot(parts: &WorkflowParts, node: &CompiledNode, slot: SlotIdx) -> bool {
    let output = node.output.slot();
    match node.kind {
        K::ForEachConcurrentStart { .. }
        | K::TogetherConcurrentStart { .. }
        | K::FirstSuccessStart { .. }
        | K::ConcurrentLaneEnd { .. } => false,
        K::ConcurrentGroupJoin { .. } => output == Some(slot),
        K::SetConst { .. }
        | K::EvalExpr { .. }
        | K::BuildObject { .. }
        | K::BuildList { .. }
        | K::Do { .. }
        | K::TogetherStart { .. }
        | K::RepeatStart { .. } => output == Some(slot),
        K::Copy { source }
        | K::ForEachJoin { output: source }
        | K::CollectFinish {
            collector_slot: source,
        }
        | K::ReduceFinish {
            accumulator: source,
        }
        | K::RepeatFinish { result: source }
        | K::AskResume { answer: source } => {
            super::secret_policy::changes(output == Some(slot), source == slot)
        }
        K::ForEachStart { item_slot, .. } => output == Some(slot) || item_slot == slot,
        K::ReduceStart {
            input, accumulator, ..
        } => output == Some(slot) || input == slot || accumulator == slot,
        K::ForEachNext { iterator_slot, .. } | K::ReduceNext { iterator_slot, .. } => {
            output == Some(slot) || iterator_slot == slot
        }
        K::TogetherBranch {
            branch,
            accumulator,
            ..
        } => branch.get() != 0 && accumulator == slot,
        K::TogetherJoin { accumulator, .. } => output.is_some_and(|out| {
            super::secret_policy::moves(out == accumulator, out == slot, accumulator == slot)
        }),
        K::CollectStart { source, .. } => output.map_or(source, core::convert::identity) == slot,
        K::CollectNext { collector_slot, .. } => collector_slot == slot,
        K::RepeatCheck { attempt_slot, .. } => attempt_slot == slot,
        K::RetryCheck { policy_slot, .. } => policy_slot == slot,
        K::Ask { .. } => node
            .routing
            .next
            .step()
            .and_then(|next| parts.nodes.get(next.as_usize()))
            .is_some_and(|resume| matches!(resume.kind, K::AskResume { answer } if answer == slot)),
        K::Nop
        | K::Choose { .. }
        | K::ChooseSlot { .. }
        | K::CollectPage { .. }
        | K::RepeatAttempt { .. }
        | K::WaitUntil { .. }
        | K::WaitEvent { .. }
        | K::ErrorHandler { .. }
        | K::Jump { .. }
        | K::Finish { .. } => false,
    }
}
