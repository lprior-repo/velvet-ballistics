#![forbid(unsafe_code)]

use super::kani_gate_08_accessor::workflow_parts_with_accessors;
use crate::gates::{validate_gate_10_node_kind_specific, validate_gate_11_loop_body_graph};
use vb_core::ids::{ConstIdx, SlotIdx, StepIdx};
use vb_core::value::ConstValue;
use vb_core::workflow::{CompiledNodeKind as Kind, WorkflowParts, node};

// A start, a body and a terminal node provide distinct boundary positions.
// Keep the actual target IDs symbolic, including the first invalid index.
fn parts(kind: Kind) -> WorkflowParts {
    let mut parts = workflow_parts_with_accessors(Box::new([]), 2, 0);
    parts.constants = Box::new([ConstValue::Null]);
    parts.nodes = Box::new([
        node(StepIdx::ZERO, kind, None, None),
        node(StepIdx::new(1), Kind::Nop, None, None),
        node(
            StepIdx::new(2),
            Kind::Finish {
                result: SlotIdx::ZERO,
            },
            None,
            None,
        ),
    ]);
    parts
}

#[kani::proof]
fn kani_gate_10_foreach_start_matches() {
    let body: StepIdx = kani::any();
    let done: StepIdx = kani::any();
    let input: SlotIdx = kani::any();
    let item_slot: SlotIdx = kani::any();
    let parts = parts(Kind::ForEachStart {
        body,
        done,
        input,
        item_slot,
        limit: 1_u32.into(),
    });
    let result = validate_gate_10_node_kind_specific(&parts);
    assert_eq!(
        result.is_ok(),
        input.get() < 2 && item_slot.get() < 2 && body.get() < 3 && done.get() < 3
    );
    std::mem::forget(parts);
}

#[kani::proof]
fn kani_gate_10_together_start_matches() {
    let branch: StepIdx = kani::any();
    let join: StepIdx = kani::any();
    let parts = parts(Kind::TogetherStart {
        branches: Box::new([branch]),
        join,
    });
    assert_eq!(
        validate_gate_10_node_kind_specific(&parts).is_ok(),
        branch.get() < 3 && join.get() < 3
    );
    std::mem::forget(parts);
}

#[kani::proof]
fn kani_gate_10_reduce_start_matches() {
    // Gate 10 checks the initial constant. Gate 11 checks the loop span.
    let initial: ConstIdx = kani::any();
    let parts = parts(Kind::ReduceStart {
        input: SlotIdx::ZERO,
        accumulator: SlotIdx::new(1),
        initial,
        limit: 1,
        body: StepIdx::new(1),
        done: StepIdx::new(2),
    });
    assert_eq!(
        validate_gate_10_node_kind_specific(&parts).is_ok(),
        initial.get() == 0
    );
    std::mem::forget(parts);
}

#[kani::proof]
fn kani_gate_10_collect_start_matches() {
    // Gate 10 accepts CollectStart; Gate 11 owns the body/done decision.
    let body: StepIdx = kani::any();
    let done: StepIdx = kani::any();
    let parts = parts(Kind::CollectStart {
        source: SlotIdx::ZERO,
        limit: 1_u32.into(),
        page_size: 1,
        body,
        done,
    });
    assert!(validate_gate_10_node_kind_specific(&parts).is_ok());
    assert_eq!(
        validate_gate_11_loop_body_graph(&parts).is_ok(),
        body.get() == 1 && done.get() == 2
    );
    std::mem::forget(parts);
}
