#![forbid(unsafe_code)]

use crate::ValidationResult;
use crate::gates;
use vb_core::action::ActionContract;
use vb_core::workflow::WorkflowParts;

pub use gates::validate_gate_07_expression_stack_depth;
pub use gates::validate_gate_08_accessor_path_segments;
pub use gates::validate_gate_09_slot_references;
pub use gates::validate_gate_10_node_kind_specific;
pub use gates::validate_gate_11_loop_body_graph;
pub use gates::validate_gate_12_action_contract_completeness;
pub use gates::validate_gate_13_no_slot_cycles;
pub use gates::validate_gate_14_slot_type_consistency;
pub use gates::validate_gate_15_determinism_proof;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValidationPipeline {
    pub gate_07_expression_stack: bool,
    pub gate_08_accessor_paths: bool,
    pub gate_09_slot_references: bool,
    pub gate_10_node_kind_specific: bool,
    pub gate_11_loop_body_graph: bool,
    pub gate_12_action_contracts: bool,
    pub gate_13_no_slot_cycles: bool,
    pub gate_14_slot_type_consistency: bool,
    pub gate_15_determinism_proof: bool,
}

impl Default for ValidationPipeline {
    fn default() -> Self {
        Self::all_gates()
    }
}

impl ValidationPipeline {
    #[must_use]
    pub const fn all_gates() -> Self {
        Self {
            gate_07_expression_stack: true,
            gate_08_accessor_paths: true,
            gate_09_slot_references: true,
            gate_10_node_kind_specific: true,
            gate_11_loop_body_graph: true,
            gate_12_action_contracts: true,
            gate_13_no_slot_cycles: true,
            gate_14_slot_type_consistency: true,
            gate_15_determinism_proof: true,
        }
    }

    #[must_use]
    pub const fn no_gates() -> Self {
        Self {
            gate_07_expression_stack: false,
            gate_08_accessor_paths: false,
            gate_09_slot_references: false,
            gate_10_node_kind_specific: false,
            gate_11_loop_body_graph: false,
            gate_12_action_contracts: false,
            gate_13_no_slot_cycles: false,
            gate_14_slot_type_consistency: false,
            gate_15_determinism_proof: false,
        }
    }

    pub fn validate(&self, parts: &WorkflowParts) -> ValidationResult<()> {
        if self.gate_07_expression_stack {
            gates::validate_gate_07_expression_stack_depth(parts)?;
        }
        if self.gate_08_accessor_paths {
            gates::validate_gate_08_accessor_path_segments(parts)?;
        }
        if self.gate_09_slot_references {
            gates::validate_gate_09_slot_references(parts)?;
        }
        if self.gate_10_node_kind_specific {
            gates::validate_gate_10_node_kind_specific(parts)?;
        }
        if self.gate_11_loop_body_graph {
            gates::validate_gate_11_loop_body_graph(parts)?;
        }
        if self.gate_13_no_slot_cycles {
            gates::validate_gate_13_no_slot_cycles(parts)?;
        }
        if self.gate_14_slot_type_consistency {
            gates::validate_gate_14_slot_type_consistency(parts)?;
        }
        if self.gate_15_determinism_proof {
            gates::validate_gate_15_determinism_proof(parts)?;
        }
        Ok(())
    }

    pub fn validate_with_contracts(
        &self,
        parts: &WorkflowParts,
        action_contracts: &[ActionContract],
    ) -> ValidationResult<()> {
        self.validate(parts)?;

        if self.gate_12_action_contracts {
            gates::validate_gate_12_action_contract_completeness(parts, action_contracts)?;
        }
        Ok(())
    }
}

pub fn validate(parts: &WorkflowParts) -> ValidationResult<()> {
    ValidationPipeline::default().validate(parts)
}

pub fn validate_with_contracts(
    parts: &WorkflowParts,
    action_contracts: &[ActionContract],
) -> ValidationResult<()> {
    ValidationPipeline::default().validate_with_contracts(parts, action_contracts)
}

#[cfg(test)]
#[path = "shared/tests.rs"]
mod tests;
