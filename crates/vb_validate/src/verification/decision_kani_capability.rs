#![forbid(unsafe_code)]

use super::kani_idempotency_contract::contract;
use crate::{ValidationError, gates::validate_no_duplicate_capability_requirements};
use vb_core::capability::Capability;

// The length guard runs before the grammar scan. Exercise the full usize
// domain without constructing a string of that length.
#[kani::proof]
fn decision_capability_name_length_bounds_are_exhaustive() {
    let length: usize = kani::any();
    let action: vb_core::ids::ActionId = kani::any();
    let index: usize = kani::any();
    let result = crate::gates::validate_capability_length(action, index, length);
    match length {
        0 => assert!(matches!(result, Err(ValidationError::CapabilityNameEmpty {
            action_id, capability_index
        }) if action_id == usize::from(action.get()) && capability_index == index)),
        1..=128 => assert!(result.is_ok()),
        _ => assert!(
            matches!(result, Err(ValidationError::CapabilityNameTooLong {
            action_id, capability_index, len, max: 128
        }) if len == length && action_id == usize::from(action.get()) && capability_index == index)
        ),
    }
}

#[kani::proof]
fn decision_capability_name_length_boundary_is_ordered() {
    let action = kani::any();
    let index = kani::any();
    assert!(crate::gates::validate_capability_length(action, index, 128).is_ok());
    assert!(matches!(
        crate::gates::validate_capability_length(action, index, 129),
        Err(ValidationError::CapabilityNameTooLong {
            len: 129,
            max: 128,
            ..
        })
    ));
}

// Three entries admit each possible first duplicate pair, including a
// non-adjacent match. Keep the action symbolic and shared across entries.
#[kani::proof]
#[kani::unwind(4)]
fn decision_duplicate_indexes_are_ordered_when_second_index_is_after_first() {
    let mut input = contract();
    let cap = |name: &str| Capability::new(Box::from(name), input.id);
    let (first, second, b, c) = match kani::any::<u8>() {
        0 => (0, 1, "a", "c"),
        1 => (0, 2, "b", "a"),
        _ => (1, 2, "b", "b"),
    };
    input.required_capabilities = Box::new([cap("a"), cap(b), cap(c)]);
    let result = validate_no_duplicate_capability_requirements(&input);
    assert!(matches!(result, Err(ValidationError::CapabilityDuplicate {
        first_index, duplicate_index, name, ..
    }) if first_index == first && duplicate_index == second && name == if first == 0 { "a" } else { "b" }));
    std::mem::forget(input);
}

// Three equal entries must stop at the first repeat, not the final pair.
#[kani::proof]
#[kani::unwind(4)]
fn decision_duplicate_detection_first_index_is_always_less_than_duplicate_index() {
    let mut input = contract();
    let cap = || Capability::new(Box::from("a"), input.id);
    input.required_capabilities = Box::new([cap(), cap(), cap()]);
    let result = validate_no_duplicate_capability_requirements(&input);
    assert!(matches!(result, Err(ValidationError::CapabilityDuplicate {
        first_index: 0, duplicate_index: 1, action_id, ..
    }) if action_id == usize::from(input.id.get())));
    std::mem::forget(input);
}
