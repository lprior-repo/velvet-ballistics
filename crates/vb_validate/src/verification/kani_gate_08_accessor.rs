#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::{ValidationError, gates::validate_gate_08_accessor_path_segments};
use vb_core::ids::{SlotIdx, StepIdx, SymbolId, WorkflowDigest};
use vb_core::workflow::{AccessorProgram, PathSegment, ResourceContract, WorkflowParts};

// Gate 8 projects only accessors and the two counts. Match vb_core's original
// 0..=3 table and path bounds (empty, singleton, interior and final entries)
// without generating unrelated recursive workflow values. This is a bounded
// table proof, not a claim about the separate path depth limit of 16.
pub(super) fn bounded_parts() -> WorkflowParts {
    let accessors: Box<[AccessorProgram]> = match kani::any::<u8>() {
        0 => Box::new([]),
        1 => Box::new([kani::any()]),
        2 => Box::new([kani::any(), kani::any()]),
        _ => Box::new([kani::any(), kani::any(), kani::any()]),
    };
    workflow_parts_with_accessors(accessors, kani::any(), kani::any())
}

pub(super) fn valid_paths(parts: &WorkflowParts) -> bool {
    parts.accessors.iter().all(|accessor| {
        accessor.root.get() < parts.slot_count
            && accessor.path.iter().all(|segment| match segment {
                PathSegment::Field(symbol) => symbol.get() < parts.symbols_count,
                PathSegment::Index(index) => *index != u32::MAX,
                _ => false,
            })
    })
}

#[kani::proof]
// Both nested iterators take at most three steps plus their final check.
#[kani::unwind(4)]
fn kani_gate_08_valid_bounded_parts_pass() {
    let parts = bounded_parts();
    let valid = valid_paths(&parts);
    let result = validate_gate_08_accessor_path_segments(&parts);
    kani::assert(
        result.is_ok() == valid,
        "Gate 8 accepts exactly the valid bounded paths",
    );
    std::mem::forget(parts);
}

#[kani::proof]
fn kani_gate_08_valid_index_without_symbols_pass() {
    let index: u32 = kani::any();

    let parts = workflow_parts_with_accessors(
        Box::new([AccessorProgram {
            root: SlotIdx::ZERO,
            path: Box::new([PathSegment::Index(index)]),
        }]),
        1,
        0,
    );

    let result = validate_gate_08_accessor_path_segments(&parts);
    kani::assert(
        result.is_ok() == (index != u32::MAX),
        "index-only accessor does not require symbols",
    );
    std::mem::forget(parts);
}

#[kani::proof]
// Three accessors/segments plus a terminating iterator check.
#[kani::unwind(4)]
fn kani_gate_08_no_panic_bounded_inputs() {
    let parts = bounded_parts();

    kani::cover(parts.accessors.is_empty(), "zero accessors covered");
    kani::cover(parts.accessors.len() == 3, "three accessors covered");
    kani::cover(
        parts
            .accessors
            .iter()
            .any(|accessor| accessor.path.len() == 3),
        "three path segments covered",
    );

    let result = validate_gate_08_accessor_path_segments(&parts);
    assert_eq!(result.is_ok(), valid_paths(&parts));
    std::mem::forget(parts);
}

#[kani::proof]
fn kani_gate_08_field_symbol_oob_rejected() {
    let symbols_count: u32 = kani::any();
    let field_id = kani::any::<u32>().max(symbols_count);

    let parts = workflow_parts_with_accessors(
        Box::new([AccessorProgram {
            root: SlotIdx::ZERO,
            path: Box::new([PathSegment::Field(SymbolId::new(field_id))]),
        }]),
        1,
        symbols_count,
    );

    let result = validate_gate_08_accessor_path_segments(&parts);
    kani::assert(
        matches!(
            result,
            Err(ValidationError::AccessorSymbolOutOfBounds { accessor_index: 0, segment_index: 0, symbol, symbols_count: count }) if symbol == field_id && count == symbols_count
        ),
        "field symbol >= symbols_count is rejected",
    );
    std::mem::forget(parts);
}

#[kani::proof]
fn kani_gate_08_index_u32_max_rejected() {
    let parts = workflow_parts_with_accessors(
        Box::new([AccessorProgram {
            root: SlotIdx::ZERO,
            path: Box::new([PathSegment::Index(u32::MAX)]),
        }]),
        1,
        0,
    );

    let result = validate_gate_08_accessor_path_segments(&parts);
    kani::assert(
        matches!(result, Err(ValidationError::AccessorPathInvalid { .. })),
        "u32::MAX index sentinel is rejected",
    );
    std::mem::forget(parts);
}

#[kani::proof]
fn kani_gate_08_root_oob_rejected() {
    let slot_count: u16 = kani::any();
    let root = kani::any::<u16>().max(slot_count);

    let parts = workflow_parts_with_accessors(
        Box::new([AccessorProgram {
            root: SlotIdx::new(root),
            path: Box::new([]),
        }]),
        slot_count,
        0,
    );

    let result = validate_gate_08_accessor_path_segments(&parts);
    kani::assert(
        matches!(result, Err(ValidationError::AccessorSlotOutOfRange { .. })),
        "root >= slot_count is rejected",
    );
    std::mem::forget(parts);
}

pub(super) fn workflow_parts_with_accessors(
    accessors: Box<[AccessorProgram]>,
    slot_count: u16,
    symbols_count: u32,
) -> WorkflowParts {
    WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from(""),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: Box::new([]),
        expressions: Box::new([]),
        accessors,
        constants: Box::new([]),
        slot_count,
        symbols_count,
        entry: StepIdx::ZERO,
        resource_contract: kani::any::<ResourceContract>(),
        step_names: Box::new([]),
        input_slots: Box::new([]),
    }
}
