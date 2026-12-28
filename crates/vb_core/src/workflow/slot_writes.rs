#![forbid(unsafe_code)]

use super::{CompiledNode, CompiledNodeKind as K};
use crate::ids::SlotIdx;

/// Every slot the runtime may write while it executes `node`. The item slot of a parallel
/// `for_each` is written for each lane, so callers that tell lanes apart take it from there.
pub(super) fn written(node: &CompiledNode) -> impl Iterator<Item = SlotIdx> {
    [node.output.slot(), node.routing.error.error_slot()]
        .into_iter()
        .chain(by_kind(node))
        .flatten()
}

fn by_kind(node: &CompiledNode) -> [Option<SlotIdx>; 2] {
    match node.kind {
        K::ForEachStart { item_slot, .. } | K::ForEachConcurrentStart { item_slot, .. } => {
            [Some(item_slot), None]
        }
        K::ForEachNext { iterator_slot, .. } | K::ReduceNext { iterator_slot, .. } => {
            [Some(iterator_slot), None]
        }
        K::TogetherBranch { accumulator, .. } | K::TogetherJoin { accumulator, .. } => {
            [Some(accumulator), None]
        }
        K::CollectStart { source, .. } if node.output.slot().is_none() => [Some(source), None],
        K::CollectNext { collector_slot, .. } => [Some(collector_slot), None],
        K::ReduceStart {
            input, accumulator, ..
        } => [Some(input), Some(accumulator)],
        K::RepeatCheck { attempt_slot, .. } => [Some(attempt_slot), None],
        K::RetryCheck { policy_slot, .. } => [Some(policy_slot), None],
        K::ErrorHandler { error_slot, .. } => [error_slot.slot(), None],
        K::AskResume { answer } => [Some(answer), None],
        K::Nop
        | K::SetConst { .. }
        | K::Copy { .. }
        | K::EvalExpr { .. }
        | K::BuildObject { .. }
        | K::BuildList { .. }
        | K::Do { .. }
        | K::Choose { .. }
        | K::ChooseSlot { .. }
        | K::ForEachJoin { .. }
        | K::TogetherStart { .. }
        | K::CollectStart { .. }
        | K::CollectPage { .. }
        | K::CollectFinish { .. }
        | K::ReduceFinish { .. }
        | K::RepeatStart { .. }
        | K::RepeatAttempt { .. }
        | K::RepeatFinish { .. }
        | K::WaitUntil { .. }
        | K::WaitEvent { .. }
        | K::Ask { .. }
        | K::Jump { .. }
        | K::Finish { .. }
        | K::TogetherConcurrentStart { .. }
        | K::FirstSuccessStart { .. }
        | K::ConcurrentLaneEnd { .. }
        | K::ConcurrentGroupJoin { .. } => [None, None],
    }
}
