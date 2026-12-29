#![forbid(unsafe_code)]

use crate::gates::gate_11_spans::check_start_span;
use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::workflow::CompiledNodeKind as Kind;

// Four nodes give two valid interior targets as well as the boundary.
// Symbolic IDs include backward, equal, forward and out-of-range edges.
fn check(kind: Kind, body: StepIdx, done: StepIdx) {
    let valid = body.get() > 0 && body.get() < done.get() && done.get() < 4;
    assert_eq!(check_start_span(0, &kind, 4).is_ok(), valid);
    std::mem::forget(kind);
}
#[kani::proof]
fn decision_gate_11_foreach_body_well_formed() {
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
fn decision_gate_11_together_body_well_formed() {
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
