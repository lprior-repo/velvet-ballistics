#![forbid(unsafe_code)]

use crate::{ValidationError, ValidationResult};
use vb_core::workflow::{CompiledNodeKind, WorkflowParts};

pub(crate) fn validate_resume_targets(parts: &WorkflowParts) -> ValidationResult<()> {
    check_resume_targets(parts).map_err(
        |ResumeError::NodeKindConstraintViolation {
             node_index,
             next_idx,
             node_count,
         }| ValidationError::NodeKindConstraintViolation {
            node_index,
            detail: format!(
                "suspension resume target {} must be forward and below node_count {}",
                next_idx, node_count
            ),
        },
    )
}

pub(crate) enum ResumeError {
    NodeKindConstraintViolation {
        node_index: usize,
        next_idx: usize,
        node_count: usize,
    },
}

pub(crate) fn check_resume_targets(parts: &WorkflowParts) -> Result<(), ResumeError> {
    let node_count = parts.nodes.len();

    for (node_index, node) in parts.nodes.iter().enumerate() {
        check_resume_target(node_index, node, node_count)?;
    }
    Ok(())
}

pub(crate) fn check_resume_target(
    node_index: usize,
    node: &vb_core::workflow::CompiledNode,
    node_count: usize,
) -> Result<(), ResumeError> {
    if !is_suspension_point(&node.kind) {
        return Ok(());
    }

    if let Some(next_step) = node.routing.next.step() {
        let next_idx = next_step.as_usize();
        if next_idx >= node_count || next_idx <= node_index {
            return Err(ResumeError::NodeKindConstraintViolation {
                node_index,
                next_idx,
                node_count,
            });
        }
    }

    Ok(())
}

fn is_suspension_point(kind: &CompiledNodeKind) -> bool {
    matches!(
        kind,
        CompiledNodeKind::Do { .. }
            | CompiledNodeKind::Ask { .. }
            | CompiledNodeKind::WaitUntil { .. }
            | CompiledNodeKind::WaitEvent { .. }
            | CompiledNodeKind::ConcurrentGroupJoin { .. }
    )
}

#[cfg(test)]
#[path = "gate_15_resume/tests.rs"]
mod tests;
