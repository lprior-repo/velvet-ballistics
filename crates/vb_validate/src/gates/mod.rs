#![forbid(unsafe_code)]

pub use vb_core::ids::{AccessorIdx, ActionId, ConstIdx, ExprIdx, SlotIdx, StepIdx, SymbolId};
pub use vb_core::workflow::{
    AccessorProgram, CompiledNode, CompiledNodeKind, ExprOp, ExprProgram, PathSegment,
    WorkflowParts,
};

pub const MAX_CAPABILITY_NAME_BYTES: usize = 128;

mod gate_07;
pub(crate) mod gate_08;
pub(crate) mod gate_09;
pub(crate) mod gate_10;
mod gate_10_refs;
mod gate_11;
pub(crate) mod gate_11_spans;
mod gate_12;
mod gate_13;
pub(crate) mod gate_14;
mod gate_15;

pub use gate_07::{compute_stack_depth, validate_gate_07_expression_stack_depth};
pub use gate_08::validate_gate_08_accessor_path_segments;
pub use gate_09::validate_gate_09_slot_references;
pub use gate_10::validate_gate_10_node_kind_specific;
pub use gate_11::validate_gate_11_loop_body_graph;
pub use gate_12::validate_gate_12_action_contract_completeness;
#[cfg(kani)]
pub(crate) use gate_12::{
    validate_capability_length, validate_no_duplicate_capability_requirements,
};
pub use gate_13::validate_gate_13_no_slot_cycles;
pub use gate_14::validate_gate_14_slot_type_consistency;
pub use gate_15::validate_gate_15_determinism_proof;

#[cfg(test)]
mod tests;

#[cfg(any(kani, test))]
use gate_08::validate_accessor_paths;

#[cfg(kani)]
#[path = "../verification/kani_gate_08_projection.rs"]
mod gate_08_projection;

#[cfg(test)]
#[path = "../gate_08_projection_tests.rs"]
mod gate_08_projection_tests;
