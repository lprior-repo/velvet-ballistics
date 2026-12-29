#![forbid(unsafe_code)]

use super::kani_gate_08_accessor::workflow_parts_with_accessors;
use crate::gates::gate_09::{NodeSlotError, validate_node_slots};
use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::workflow::{CompiledNodeKind, node, node_with_handler};

// Each slot comparison depends only on this one reference and slot_count.
fn check(slot: SlotIdx, kind: CompiledNodeKind, error_route: bool) {
    let count: u16 = kani::any();
    let mut parts = workflow_parts_with_accessors(Box::new([]), count, 0);
    let entry = if error_route {
        node_with_handler(StepIdx::ZERO, kind, None, None, StepIdx::ZERO, Some(slot))
    } else {
        node(StepIdx::ZERO, kind, Some(slot), None)
    };
    parts.nodes = Box::new([entry]);
    let result = parts
        .nodes
        .iter()
        .enumerate()
        .try_for_each(|(i, n)| validate_node_slots(n, i, usize::from(count)));
    if slot.get() < count {
        assert!(result.is_ok());
    } else {
        assert!(
            matches!(result,Err(NodeSlotError::SlotReferenceOutOfRange{slot:actual,slot_count,..}) if actual == slot.as_usize() && slot_count == usize::from(count))
        );
    }
    std::mem::forget(parts);
}
#[kani::proof]
// At most two nodes plus iterator exit. Diagnostics are rendered after validation.
#[kani::unwind(7)]
fn decision_gate_09_output_bounds() {
    check(kani::any(), CompiledNodeKind::Nop, false);
}
#[kani::proof]
// At most two nodes plus iterator exit. Diagnostics are rendered after validation.
#[kani::unwind(7)]
fn decision_gate_09_error_slot_bounds() {
    check(kani::any(), CompiledNodeKind::Nop, true);
}
#[kani::proof]
// At most two nodes plus iterator exit. Diagnostics are rendered after validation.
#[kani::unwind(7)]
fn decision_gate_09_no_ub() {
    // One valid prefix makes a bad second read observable.
    let count: u16 = kani::any();
    let source: SlotIdx = kani::any();
    let mut parts = workflow_parts_with_accessors(Box::new([]), count, 0);
    parts.nodes = Box::new([
        node(
            StepIdx::ZERO,
            CompiledNodeKind::Nop,
            None,
            Some(StepIdx::new(1)),
        ),
        node(
            StepIdx::new(1),
            CompiledNodeKind::Copy { source },
            None,
            None,
        ),
    ]);
    assert_eq!(
        parts
            .nodes
            .iter()
            .enumerate()
            .try_for_each(|(i, n)| validate_node_slots(n, i, usize::from(count)))
            .is_ok(),
        source.get() < count
    );
    std::mem::forget(parts);
}
