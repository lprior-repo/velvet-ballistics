#![forbid(unsafe_code)]

use vb_core::workflow::CompiledNodeKind;

use super::tick_rows::{ROWS_PER_UNIT, SLOT_ROWS_MAX};

/// Most slot rows one drive step of this node kind writes.
///
/// `CompiledNodeKind` is non-exhaustive, so unknown future kinds take the
/// largest bound; the test below pins every kind known today.
pub(crate) const fn slot_rows(kind: &CompiledNodeKind) -> usize {
    match kind {
        CompiledNodeKind::ReduceStart { .. } => SLOT_ROWS_MAX,
        CompiledNodeKind::ForEachNext { .. } | CompiledNodeKind::ReduceNext { .. } => 2,
        CompiledNodeKind::Do { .. } | CompiledNodeKind::Ask { .. } => 0,
        CompiledNodeKind::Nop
        | CompiledNodeKind::SetConst { .. }
        | CompiledNodeKind::Copy { .. }
        | CompiledNodeKind::EvalExpr { .. }
        | CompiledNodeKind::BuildObject { .. }
        | CompiledNodeKind::BuildList { .. }
        | CompiledNodeKind::Choose { .. }
        | CompiledNodeKind::ChooseSlot { .. }
        | CompiledNodeKind::ForEachStart { .. }
        | CompiledNodeKind::ForEachJoin { .. }
        | CompiledNodeKind::TogetherStart { .. }
        | CompiledNodeKind::TogetherBranch { .. }
        | CompiledNodeKind::TogetherJoin { .. }
        | CompiledNodeKind::CollectStart { .. }
        | CompiledNodeKind::CollectPage { .. }
        | CompiledNodeKind::CollectNext { .. }
        | CompiledNodeKind::CollectFinish { .. }
        | CompiledNodeKind::ReduceFinish { .. }
        | CompiledNodeKind::RepeatStart { .. }
        | CompiledNodeKind::RepeatAttempt { .. }
        | CompiledNodeKind::RepeatCheck { .. }
        | CompiledNodeKind::RepeatFinish { .. }
        | CompiledNodeKind::WaitUntil { .. }
        | CompiledNodeKind::WaitEvent { .. }
        | CompiledNodeKind::AskResume { .. }
        | CompiledNodeKind::RetryCheck { .. }
        | CompiledNodeKind::ErrorHandler { .. }
        | CompiledNodeKind::Jump { .. }
        | CompiledNodeKind::Finish { .. }
        | CompiledNodeKind::ForEachConcurrentStart { .. }
        | CompiledNodeKind::TogetherConcurrentStart { .. }
        | CompiledNodeKind::FirstSuccessStart { .. }
        | CompiledNodeKind::ConcurrentLaneEnd { .. }
        | CompiledNodeKind::ConcurrentGroupJoin { .. } => 1,
        _ => SLOT_ROWS_MAX,
    }
}

/// Rows one unit of this kind can add, using the same accounting as `ROWS_PER_UNIT`.
pub(crate) const fn unit_rows(kind: &CompiledNodeKind) -> usize {
    1 + 1 + slot_rows(kind) + 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use vb_core::ids::{ActionId, ConstIdx, SlotIdx, StepIdx};
    use vb_core::workflow::{CompiledNodeKind as K, ExprBranch};

    fn every_kind() -> Vec<K> {
        let s = SlotIdx::new(0);
        let t = StepIdx::new(0);
        vec![
            K::Nop,
            K::SetConst {
                value: ConstIdx::new(0),
            },
            K::Copy { source: s },
            K::EvalExpr {
                expr: vb_core::ids::ExprIdx::new(0),
            },
            K::BuildObject {
                fields: Box::from([]),
            },
            K::BuildList {
                items: Box::from([]),
            },
            K::Do {
                action: ActionId::new(0),
                input: s,
            },
            K::Choose {
                branches: Box::<[ExprBranch]>::from([]),
                otherwise: None.into(),
            },
            K::ChooseSlot {
                branches: Box::from([]),
                otherwise: None.into(),
            },
            K::ForEachStart {
                input: s,
                item_slot: s,
                limit: 1.into(),
                body: t,
                done: t,
            },
            K::ForEachNext {
                iterator_slot: s,
                body: t,
                done: t,
            },
            K::ForEachJoin { output: s },
            K::TogetherStart {
                branches: Box::from([]),
                join: t,
            },
            K::TogetherBranch {
                branch: vb_core::ids::BranchIdx::new(0),
                entry: t,
                join: t,
                accumulator: s,
            },
            K::TogetherJoin {
                branch_count: vb_core::ids::BranchCount::new(0),
                accumulator: s,
            },
            K::CollectStart {
                source: s,
                limit: 1.into(),
                page_size: 1,
                body: t,
                done: t,
            },
            K::CollectPage {
                collector_slot: s,
                body: t,
                done: t,
            },
            K::CollectNext {
                collector_slot: s,
                body: t,
                done: t,
            },
            K::CollectFinish { collector_slot: s },
            K::ReduceStart {
                limit: 1,
                input: s,
                accumulator: s,
                initial: ConstIdx::new(0),
                body: t,
                done: t,
            },
            K::ReduceNext {
                iterator_slot: s,
                accumulator: s,
                body: t,
                done: t,
            },
            K::ReduceFinish { accumulator: s },
            K::RepeatStart {
                max_attempts: 1.into(),
                body: t,
                done: t,
            },
            K::RepeatAttempt {
                attempt_slot: s,
                body: t,
                done: t,
            },
            K::RepeatCheck {
                attempt_slot: s,
                done: t,
            },
            K::RepeatFinish { result: s },
            K::WaitUntil { deadline_slot: s },
            K::WaitEvent {
                event: s,
                timeout_slot: None.into(),
            },
            K::Ask {
                prompt: s,
                timeout_slot: None.into(),
            },
            K::AskResume { answer: s },
            K::RetryCheck {
                policy_slot: s,
                body: t,
                exhausted: t,
            },
            K::ErrorHandler {
                body: t,
                handler: t,
                error_slot: None.into(),
            },
            K::Jump { target: t },
            K::Finish { result: s },
            K::ForEachConcurrentStart {
                input: s,
                item_slot: s,
                limit: 1.into(),
                at_once: vb_core::ids::BranchCount::new(1),
                body: t,
                join: t,
            },
            K::TogetherConcurrentStart {
                branches: Box::from([]),
                join: t,
            },
            K::FirstSuccessStart {
                branches: Box::from([]),
                join: t,
            },
            K::ConcurrentLaneEnd {
                owner: t,
                result: None,
            },
            K::ConcurrentGroupJoin { owner: t },
        ]
    }

    #[test]
    fn every_node_kind_fits_the_unit_row_bound() {
        let kinds = every_kind();
        assert_eq!(
            kinds.len(),
            39,
            "every CompiledNodeKind variant must be listed"
        );
        for kind in &kinds {
            assert!(
                unit_rows(kind) <= ROWS_PER_UNIT,
                "{kind:?} can add {} rows in one unit, above {ROWS_PER_UNIT}",
                unit_rows(kind)
            );
        }
    }
}
