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

    // Keep ordering and first-error propagation independent of diagnostic construction.
    pub(crate) fn compose<'a, E>(
        &self,
        contracts: Option<&'a [ActionContract]>,
        mut check: impl FnMut(Gate<'a>) -> Result<(), E>,
    ) -> Result<(), E> {
        if self.gate_07_expression_stack {
            check(Gate::ExpressionStack)?;
        }
        if self.gate_08_accessor_paths {
            check(Gate::AccessorPaths)?;
        }
        if self.gate_09_slot_references {
            check(Gate::SlotReferences)?;
        }
        if self.gate_10_node_kind_specific {
            check(Gate::NodeKind)?;
        }
        if self.gate_11_loop_body_graph {
            check(Gate::LoopGraph)?;
        }
        if self.gate_13_no_slot_cycles {
            check(Gate::SlotCycles)?;
        }
        if self.gate_14_slot_type_consistency {
            check(Gate::SlotTypes)?;
        }
        if self.gate_15_determinism_proof {
            check(Gate::Determinism)?;
        }
        if self.gate_12_action_contracts
            && let Some(contracts) = contracts
        {
            check(Gate::Contracts(contracts))?;
        }
        Ok(())
    }
}

pub(crate) enum Gate<'a> {
    ExpressionStack,
    AccessorPaths,
    SlotReferences,
    NodeKind,
    LoopGraph,
    SlotCycles,
    SlotTypes,
    Determinism,
    Contracts(&'a [ActionContract]),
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
