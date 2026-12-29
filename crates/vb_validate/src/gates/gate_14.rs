#![forbid(unsafe_code)]

use crate::{ValidationError, ValidationResult};
use vb_core::workflow::{SlotFlowError, WorkflowParts};

pub fn validate_gate_14_slot_type_consistency(parts: &WorkflowParts) -> ValidationResult<()> {
    map_slot_flow(vb_core::workflow::validate_slot_flow(parts))
}

pub(crate) fn map_slot_flow(flow: Result<(), SlotFlowError>) -> ValidationResult<()> {
    flow.map_err(|error| {
        if error.reason == vb_core::workflow::SlotFlowFailure::ConflictingConstantWrites
            && let Some(slot) = error.slot
        {
            return ValidationError::SlotTypeInconsistency {
                slot: slot.as_usize(),
            };
        }
        ValidationError::TypeMismatch {
            expected: "valid compiled slot flow".to_owned(),
            found: error.to_string(),
        }
    })
}
