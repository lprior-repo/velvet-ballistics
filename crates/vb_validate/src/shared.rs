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

#[path = "shared/order.rs"]
mod order;
pub(crate) use order::Gate;
pub use order::ValidationPipeline;

impl ValidationPipeline {
    pub fn validate(&self, parts: &WorkflowParts) -> ValidationResult<()> {
        self.run(parts, None)
    }

    pub fn validate_with_contracts(
        &self,
        parts: &WorkflowParts,
        action_contracts: &[ActionContract],
    ) -> ValidationResult<()> {
        self.run(parts, Some(action_contracts))
    }

    fn run(
        &self,
        parts: &WorkflowParts,
        contracts: Option<&[ActionContract]>,
    ) -> ValidationResult<()> {
        self.compose(contracts, |gate| match gate {
            Gate::ExpressionStack => gates::validate_gate_07_expression_stack_depth(parts),
            Gate::AccessorPaths => gates::validate_gate_08_accessor_path_segments(parts),
            Gate::SlotReferences => gates::validate_gate_09_slot_references(parts),
            Gate::NodeKind => gates::validate_gate_10_node_kind_specific(parts),
            Gate::LoopGraph => gates::validate_gate_11_loop_body_graph(parts),
            Gate::SlotCycles => gates::validate_gate_13_no_slot_cycles(parts),
            Gate::SlotTypes => gates::validate_gate_14_slot_type_consistency(parts),
            Gate::Determinism => gates::validate_gate_15_determinism_proof(parts),
            Gate::Contracts(contracts) => {
                gates::validate_gate_12_action_contract_completeness(parts, contracts)
            }
        })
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
