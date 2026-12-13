#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::ValidationError;
use crate::schema::{FieldValue, StepDoc, validate_single_primitive};

fn single_field_step(field: &str) -> StepDoc {
    StepDoc::from_pairs(vec![(field.to_owned(), FieldValue::Empty)])
}

fn primitive_is_accepted(field: &str) -> bool {
    validate_single_primitive(&single_field_step(field)).is_ok()
}

fn primitive_is_rejected_as_missing(field: &str) -> bool {
    matches!(
        validate_single_primitive(&single_field_step(field)),
        Err(ValidationError::MissingStepPrimitive)
    )
}

#[kani::proof]
#[kani::unwind(16)]
fn step_primitives_no_parallel_harness() {
    kani::assert(
        primitive_is_rejected_as_missing("parallel"),
        "STEP_PRIMITIVES must NOT contain \"parallel\" (use \"together\" instead)",
    );
}

#[kani::proof]
#[kani::unwind(16)]
fn step_primitives_no_aggregate_harness() {
    kani::assert(
        primitive_is_rejected_as_missing("aggregate"),
        "STEP_PRIMITIVES must NOT contain \"aggregate\" (use \"reduce\" instead)",
    );
}

#[kani::proof]
#[kani::unwind(16)]
fn step_primitives_contains_together_harness() {
    kani::assert(
        primitive_is_accepted("together"),
        "STEP_PRIMITIVES must contain \"together\" (canonical name)",
    );
}

#[kani::proof]
#[kani::unwind(16)]
fn step_primitives_contains_reduce_harness() {
    kani::assert(
        primitive_is_accepted("reduce"),
        "STEP_PRIMITIVES must contain \"reduce\" (canonical name)",
    );
}
