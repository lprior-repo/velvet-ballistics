#![forbid(unsafe_code)]

use crate::ValidationResult;
use vb_core::workflow::WorkflowParts;

pub fn validate_gate_15_determinism_proof(parts: &WorkflowParts) -> ValidationResult<()> {
    crate::gate_15_resume::validate_resume_targets(parts)
}
