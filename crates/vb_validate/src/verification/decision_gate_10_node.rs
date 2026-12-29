#![forbid(unsafe_code)]

use crate::gates::{
    gate_10::{Limits, check_start},
    gate_11_spans::check_start_span,
};
use vb_core::ids::{ConstIdx, SlotIdx, StepIdx};
use vb_core::workflow::CompiledNodeKind as Kind;

// Project a start, a body and a terminal node onto the actual gate inputs.
const LIMITS: Limits = Limits {
    slots: 2,
    consts: 1,
    exprs: 0,
    nodes: 3,
    symbols: 0,
};

#[kani::proof]
fn decision_gate_10_foreach_start_matches() {
    let body: StepIdx = kani::any();
    let done: StepIdx = kani::any();
    let input: SlotIdx = kani::any();
    let item_slot: SlotIdx = kani::any();
    let kind = Kind::ForEachStart {
        body,
        done,
        input,
        item_slot,
        limit: 1_u32.into(),
    };
    let result = check_start(&kind, LIMITS);
    assert_eq!(
        result.is_ok(),
        input.get() < 2 && item_slot.get() < 2 && body.get() < 3 && done.get() < 3
    );
    std::mem::forget(kind);
}

#[kani::proof]
fn decision_gate_10_together_start_matches() {
    let branch: StepIdx = kani::any();
    let join: StepIdx = kani::any();
    let kind = Kind::TogetherStart {
        branches: Box::new([branch]),
        join,
    };
    assert_eq!(
        check_start(&kind, LIMITS).is_ok(),
        branch.get() < 3 && join.get() < 3
    );
    std::mem::forget(kind);
}

#[kani::proof]
fn decision_gate_10_reduce_start_matches() {
    // Gate 10 checks the initial constant. Gate 11 checks the loop span.
    let initial: ConstIdx = kani::any();
    let kind = Kind::ReduceStart {
        input: SlotIdx::ZERO,
        accumulator: SlotIdx::new(1),
        initial,
        limit: 1,
        body: StepIdx::new(1),
        done: StepIdx::new(2),
    };
    assert_eq!(check_start(&kind, LIMITS).is_ok(), initial.get() == 0);
    std::mem::forget(kind);
}

#[kani::proof]
fn decision_gate_10_collect_start_matches() {
    // Gate 10 accepts CollectStart; Gate 11 owns the body/done decision.
    let body: StepIdx = kani::any();
    let done: StepIdx = kani::any();
    let kind = Kind::CollectStart {
        source: SlotIdx::ZERO,
        limit: 1_u32.into(),
        page_size: 1,
        body,
        done,
    };
    assert!(check_start(&kind, LIMITS).is_ok());
    assert_eq!(
        check_start_span(0, &kind, LIMITS.nodes).is_ok(),
        body.get() == 1 && done.get() == 2
    );
    std::mem::forget(kind);
}
