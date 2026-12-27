#![forbid(unsafe_code)]

use super::kani_gate_08_accessor::workflow_parts_with_accessors;
use crate::{ValidationError, gates::validate_gate_09_slot_references};
use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::workflow::{CompiledNodeKind, node, node_with_handler};

// A diagnostic's rendered text is outside the slot and target properties.
// Formatting a rejected edge expands recursive std::fmt::PadAdapter calls
// under CBMC. Keep all production checks and structured error data.
pub(super) fn diagnostic_text(_: std::fmt::Arguments<'_>) -> String {
    String::new()
}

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
    let result = validate_gate_09_slot_references(&parts);
    if slot.get() < count {
        assert!(result.is_ok());
    } else {
        assert!(
            matches!(result,Err(ValidationError::SlotReferenceOutOfRange{slot:actual,slot_count,..}) if actual == slot.as_usize() && slot_count == usize::from(count))
        );
    }
    std::mem::forget(parts);
}
#[kani::proof]
// Only diagnostic rendering is stubbed. See gate_09_slots::diagnostic_text.
#[kani::stub(std::fmt::format, super::gate_09_slots::diagnostic_text)]
fn kani_gate_09_output_bounds() {
    check(kani::any(), CompiledNodeKind::Nop, false);
}
#[kani::proof]
// Only diagnostic rendering is stubbed. See gate_09_slots::diagnostic_text.
#[kani::stub(std::fmt::format, super::gate_09_slots::diagnostic_text)]
fn kani_gate_09_error_slot_bounds() {
    check(kani::any(), CompiledNodeKind::Nop, true);
}
#[kani::proof]
// Only diagnostic rendering is stubbed. See gate_09_slots::diagnostic_text.
#[kani::stub(std::fmt::format, super::gate_09_slots::diagnostic_text)]
fn kani_gate_09_no_ub() {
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
        validate_gate_09_slot_references(&parts).is_ok(),
        source.get() < count
    );
    std::mem::forget(parts);
}
