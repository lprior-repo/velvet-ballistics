#![forbid(unsafe_code)]

use crate::{ValidationError, ValidationResult};
use vb_core::workflow::{CompiledNodeKind, WorkflowParts};

pub(crate) fn validate_resume_targets(parts: &WorkflowParts) -> ValidationResult<()> {
    let node_count = parts.nodes.len();

    for (node_index, node) in parts.nodes.iter().enumerate() {
        if !is_suspension_point(&node.kind) {
            continue;
        }

        if let Some(next_step) = node.routing.next.step() {
            let next_idx = next_step.as_usize();
            if next_idx >= node_count || next_idx <= node_index {
                return Err(ValidationError::NodeKindConstraintViolation {
                    node_index,
                    detail: format!(
                        "suspension resume target {} must be forward and below node_count {}",
                        next_idx, node_count
                    ),
                });
            }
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
