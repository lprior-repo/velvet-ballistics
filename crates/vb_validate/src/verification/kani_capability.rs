#![forbid(unsafe_code)]

use super::{
    kani_gate_08_accessor::workflow_parts_with_accessors, kani_idempotency_contract::contract,
};
use crate::{
    ValidationError, ValidationResult, gates::validate_gate_12_action_contract_completeness,
};
use vb_core::capability::Capability;
use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::workflow::{CompiledNodeKind, node};

// A static ASCII prefix of every requested length keeps allocation and
// repetition loops out of the fixture. Every offset is a UTF-8 boundary.
const NAME: &str = concat!(
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
);

// One Do node and its one matching contract isolate capability validation
// from missing/orphan contract errors. All names use the same action ID.
fn validate(names: &[&str]) -> ValidationResult<()> {
    let mut input = contract();
    let mut parts = workflow_parts_with_accessors(Box::new([]), 1, 0);
    parts.nodes = Box::new([node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: input.id,
            input: SlotIdx::ZERO,
        },
        None,
        None,
    )]);
    input.required_capabilities = names
        .iter()
        .map(|name| Capability::new(Box::from(*name), input.id))
        .collect();
    let result =
        validate_gate_12_action_contract_completeness(&parts, std::slice::from_ref(&input));
    std::mem::forget(parts);
    std::mem::forget(input);
    result
}

#[kani::proof]
// Grammar validation visits at most 128 bytes and the iterator exit.
// Longer names are rejected by the length check before the grammar scan.
#[kani::unwind(129)]
fn capability_name_length_boundary_is_ordered() {
    let length = if kani::any() { 128 } else { 129 };
    let result = validate(&[&NAME[..length]]);
    if length == 128 {
        assert!(result.is_ok());
    } else {
        assert!(matches!(
            result,
            Err(ValidationError::CapabilityNameTooLong {
                len: 129,
                max: 128,
                ..
            })
        ));
    }
}

#[kani::proof]
// At most 128 accepted bytes, followed by the iterator exit.
#[kani::unwind(129)]
fn capability_name_length_bounds_are_exhaustive() {
    let length = kani::any::<usize>().min(256);
    let result = validate(&[&NAME[..length]]);
    match length {
        0 => assert!(matches!(
            result,
            Err(ValidationError::CapabilityNameEmpty { .. })
        )),
        1..=128 => assert!(result.is_ok()),
        _ => assert!(
            matches!(result, Err(ValidationError::CapabilityNameTooLong { len, max: 128, .. }) if len == length)
        ),
    }
}

fn check_duplicate<const N: usize>(mut names: [&str; N]) {
    let first = kani::any::<usize>().min(N - 2);
    let second = kani::any::<usize>().clamp(first + 1, N - 1);
    names[second] = names[first];
    assert!(
        matches!(validate(&names), Err(ValidationError::CapabilityDuplicate {
        first_index, duplicate_index, name, ..
    }) if first_index == first && duplicate_index == second && first_index < duplicate_index && name == names[first])
    );
}

#[kani::proof]
// Eight capabilities, plus a terminating check, cover the original index range.
#[kani::unwind(9)]
fn duplicate_indexes_are_ordered_when_second_index_is_after_first() {
    check_duplicate(["a", "b", "c", "d", "e", "f", "g", "h"]);
}

#[kani::proof]
// Sixteen capabilities, plus a terminating check, cover the original index range.
#[kani::unwind(17)]
fn duplicate_detection_first_index_is_always_less_than_duplicate_index() {
    check_duplicate([
        "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p",
    ]);
}
