#![forbid(unsafe_code)]

use super::kani_gate_08_accessor::workflow_parts_with_accessors;
use crate::{ValidationError, ValidationResult, gates::validate_gate_08_accessor_path_segments};
use vb_core::ids::{SlotIdx, SymbolId};
use vb_core::workflow::{AccessorProgram, PathSegment};

// A single accessor isolates each scalar comparison. No upper bound is
// required on the symbolic IDs or counts, including their maximum values.
fn check(
    root: u16,
    slot_count: u16,
    symbols_count: u32,
    path: Box<[PathSegment]>,
) -> ValidationResult<()> {
    let parts = workflow_parts_with_accessors(
        Box::new([AccessorProgram {
            root: SlotIdx::new(root),
            path,
        }]),
        slot_count,
        symbols_count,
    );
    let result = validate_gate_08_accessor_path_segments(&parts);
    std::mem::forget(parts);
    result
}

#[kani::proof]
fn verify_field_symbol_bound_is_complete_for_small_values() {
    let symbols_count: u32 = kani::any();
    let field_id: u32 = kani::any();
    // Match every field directly. Derived equality also explores string
    // comparisons for unrelated variants even though these errors have no text.
    let result = check(
        0,
        1,
        symbols_count,
        Box::new([PathSegment::Field(SymbolId::new(field_id))]),
    );
    if field_id < symbols_count {
        assert!(result.is_ok());
    } else {
        assert!(matches!(
            result,
            Err(ValidationError::AccessorSymbolOutOfBounds {
                accessor_index: 0,
                segment_index: 0,
                symbol,
                symbols_count: count,
            }) if symbol == field_id && count == symbols_count
        ));
    }
}

#[kani::proof]
fn verify_root_bound_is_complete_for_small_values() {
    let slot_count: u16 = kani::any();
    let root: u16 = kani::any();
    let result = check(root, slot_count, 1, Box::new([]));
    if root < slot_count {
        assert!(result.is_ok());
    } else {
        assert!(matches!(
            result,
            Err(ValidationError::AccessorSlotOutOfRange {
                accessor_index: 0,
                slot,
                slot_count: count,
            }) if slot == usize::from(root) && count == usize::from(slot_count)
        ));
    }
}

#[kani::proof]
fn verify_index_sentinel_classification_is_complete() {
    let index: u32 = kani::any();
    let result = check(0, 1, 0, Box::new([PathSegment::Index(index)]));
    if index == u32::MAX {
        assert!(matches!(
            result,
            Err(ValidationError::AccessorPathInvalid {
                accessor_index: 0,
                segment_index: 0,
            })
        ));
    } else {
        assert!(result.is_ok());
    }
}

#[kani::proof]
fn verify_root_before_path_error_precedence() {
    let slot_count: u16 = kani::any();
    let root = kani::any::<u16>().max(slot_count);
    assert_eq!(
        check(
            root,
            slot_count,
            1,
            Box::new([PathSegment::Index(u32::MAX)])
        ),
        Err(ValidationError::AccessorSlotOutOfRange {
            accessor_index: 0,
            slot: usize::from(root),
            slot_count: usize::from(slot_count),
        })
    );
}
