#![forbid(unsafe_code)]
mod nested_bounds;
#[path = "validate/nested_together.rs"]
mod nested_together;
pub use nested_together::validate_no_nested_together;

use crate::workflow::{CompiledWorkflow, WorkflowError, WorkflowParts};

pub fn validate_compiled_workflow(parts: &WorkflowParts) -> Result<(), WorkflowError> {
    CompiledWorkflow::try_from_parts(parts.clone())?;
    Ok(())
}

pub fn validate_resource_contract(parts: &WorkflowParts) -> Result<(), WorkflowError> {
    crate::workflow::check_resource_contract_limits(&parts.resource_contract)
}

pub fn validate_node_bounds(parts: &WorkflowParts) -> Result<(), WorkflowError> {
    let node_count = parts.nodes.len();
    for node in &parts.nodes {
        if node.id.as_usize() >= node_count {
            return Err(WorkflowError::StepOutOfBounds { step: node.id });
        }
        if let Some(next) = node.routing.next.step()
            && next.as_usize() >= node_count
        {
            return Err(WorkflowError::StepOutOfBounds { step: next });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
