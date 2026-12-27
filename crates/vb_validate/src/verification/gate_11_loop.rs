#![forbid(unsafe_code)]
use super::kani_gate_08_accessor::workflow_parts_with_accessors;
use crate::gates::validate_gate_11_loop_body_graph;
use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::workflow::{CompiledNodeKind as Kind, node};

// Four nodes give two valid interior targets as well as the boundary.
// Symbolic IDs include backward, equal, forward and out-of-range edges.
fn check(kind: Kind, body: StepIdx, done: StepIdx) {
    let mut parts = workflow_parts_with_accessors(Box::new([]), 2, 0);
    parts.nodes = Box::new([
        node(StepIdx::ZERO, kind, None, None),
        node(StepIdx::new(1), Kind::Nop, None, None),
        node(StepIdx::new(2), Kind::Nop, None, None),
        node(
            StepIdx::new(3),
            Kind::Finish {
                result: SlotIdx::ZERO,
            },
            None,
            None,
        ),
    ]);
    let valid = body.get() > 0 && body.get() < done.get() && done.get() < 4;
    assert_eq!(validate_gate_11_loop_body_graph(&parts).is_ok(), valid);
    std::mem::forget(parts);
}
#[kani::proof]
fn kani_gate_11_foreach_body_well_formed() {
    let body = kani::any();
    let done = kani::any();
    check(
        Kind::ForEachStart {
            body,
            done,
            input: SlotIdx::ZERO,
            item_slot: SlotIdx::new(1),
            limit: 1_u32.into(),
        },
        body,
        done,
    );
}
#[kani::proof]
fn kani_gate_11_together_body_well_formed() {
    let branch = kani::any();
    let join = kani::any();
    check(
        Kind::TogetherStart {
            branches: Box::new([branch]),
            join,
        },
        branch,
        join,
    );
}
