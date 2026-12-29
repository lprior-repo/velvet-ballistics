#![forbid(unsafe_code)]

use crate::{ValidationError, ValidationResult};
use vb_core::ids::SlotIdx;
use vb_core::workflow::{CompiledNode, CompiledNodeKind, ExprOp, ExprProgram, WorkflowParts};

pub fn validate_gate_09_slot_references(parts: &WorkflowParts) -> ValidationResult<()> {
    let slot_count = usize::from(parts.slot_count);
    for (node_index, node) in parts.nodes.iter().enumerate() {
        validate_node_slots(node, node_index, slot_count).map_err(ValidationError::from)?;
    }
    for (expr_index, expr) in parts.expressions.iter().enumerate() {
        validate_expr_slots(expr, expr_index, slot_count)?;
    }
    for (input_index, input_slot) in parts.input_slots.iter().enumerate() {
        if input_slot.slot.as_usize() >= slot_count {
            return Err(ValidationError::SlotReferenceOutOfRange {
                slot: input_slot.slot.as_usize(),
                slot_count,
                context: format!("input_slot {input_index}"),
            });
        }
    }
    Ok(())
}

pub(crate) enum NodeSlotError {
    SlotReferenceOutOfRange {
        slot: usize,
        slot_count: usize,
        node_index: usize,
    },
    Unsupported {
        node_index: usize,
    },
}
impl From<NodeSlotError> for ValidationError {
    fn from(error: NodeSlotError) -> Self {
        match error {
            NodeSlotError::SlotReferenceOutOfRange {
                slot,
                slot_count,
                node_index,
            } => Self::SlotReferenceOutOfRange {
                slot,
                slot_count,
                context: format!("node {node_index}"),
            },
            NodeSlotError::Unsupported { node_index } => Self::NodeKindConstraintViolation {
                node_index,
                detail: "unsupported node kind".to_string(),
            },
        }
    }
}

pub(crate) fn validate_node_slots(
    node: &CompiledNode,
    node_index: usize,
    slot_count: usize,
) -> Result<(), NodeSlotError> {
    if let Some(output) = node.output.slot() {
        check_slot(output, node_index, slot_count)?;
    }
    if let Some(error_slot) = node.routing.error.error_slot() {
        check_slot(error_slot, node_index, slot_count)?;
    }
    match &node.kind {
        CompiledNodeKind::Nop
        | CompiledNodeKind::SetConst { .. }
        | CompiledNodeKind::Finish { .. } => {}
        CompiledNodeKind::Copy { source } => {
            check_slot(*source, node_index, slot_count)?;
        }
        CompiledNodeKind::EvalExpr { .. } => {}
        CompiledNodeKind::BuildObject { fields } => {
            for (_, slot) in fields.iter() {
                check_slot(*slot, node_index, slot_count)?;
            }
        }
        CompiledNodeKind::BuildList { items } => {
            for slot in items.iter() {
                check_slot(*slot, node_index, slot_count)?;
            }
        }
        CompiledNodeKind::Do { input, .. } => {
            check_slot(*input, node_index, slot_count)?;
        }
        CompiledNodeKind::Choose { .. } | CompiledNodeKind::ChooseSlot { .. } => {}
        CompiledNodeKind::ForEachStart {
            input, item_slot, ..
        } => {
            check_slot(*input, node_index, slot_count)?;
            check_slot(*item_slot, node_index, slot_count)?;
        }
        CompiledNodeKind::ForEachNext { iterator_slot, .. } => {
            check_slot(*iterator_slot, node_index, slot_count)?;
        }
        CompiledNodeKind::ForEachJoin { output } => {
            check_slot(*output, node_index, slot_count)?;
        }
        CompiledNodeKind::TogetherStart { .. } => {}
        CompiledNodeKind::TogetherBranch { accumulator, .. } => {
            check_slot(*accumulator, node_index, slot_count)?;
        }
        CompiledNodeKind::TogetherJoin { accumulator, .. } => {
            check_slot(*accumulator, node_index, slot_count)?;
        }
        CompiledNodeKind::CollectStart { source, .. } => {
            check_slot(*source, node_index, slot_count)?;
        }
        CompiledNodeKind::CollectPage { collector_slot, .. } => {
            check_slot(*collector_slot, node_index, slot_count)?;
        }
        CompiledNodeKind::CollectNext { collector_slot, .. } => {
            check_slot(*collector_slot, node_index, slot_count)?;
        }
        CompiledNodeKind::CollectFinish { collector_slot } => {
            check_slot(*collector_slot, node_index, slot_count)?;
        }
        CompiledNodeKind::ReduceStart {
            input, accumulator, ..
        } => {
            check_slot(*input, node_index, slot_count)?;
            check_slot(*accumulator, node_index, slot_count)?;
        }
        CompiledNodeKind::ReduceNext {
            iterator_slot,
            accumulator,
            ..
        } => {
            check_slot(*iterator_slot, node_index, slot_count)?;
            check_slot(*accumulator, node_index, slot_count)?;
        }
        CompiledNodeKind::ReduceFinish { accumulator } => {
            check_slot(*accumulator, node_index, slot_count)?;
        }
        CompiledNodeKind::RepeatStart { .. } => {}
        CompiledNodeKind::RepeatAttempt { attempt_slot, .. } => {
            check_slot(*attempt_slot, node_index, slot_count)?;
        }
        CompiledNodeKind::RepeatCheck { attempt_slot, .. } => {
            check_slot(*attempt_slot, node_index, slot_count)?;
        }
        CompiledNodeKind::RepeatFinish { result } => {
            check_slot(*result, node_index, slot_count)?;
        }
        CompiledNodeKind::WaitUntil { deadline_slot } => {
            check_slot(*deadline_slot, node_index, slot_count)?;
        }
        CompiledNodeKind::WaitEvent {
            event,
            timeout_slot,
        } => {
            check_slot(*event, node_index, slot_count)?;
            if let Some(timeout) = timeout_slot.slot() {
                check_slot(timeout, node_index, slot_count)?;
            }
        }
        CompiledNodeKind::Ask {
            prompt,
            timeout_slot,
        } => {
            check_slot(*prompt, node_index, slot_count)?;
            if let Some(timeout) = timeout_slot.slot() {
                check_slot(timeout, node_index, slot_count)?;
            }
        }
        CompiledNodeKind::AskResume { answer } => {
            check_slot(*answer, node_index, slot_count)?;
        }
        CompiledNodeKind::RetryCheck { policy_slot, .. } => {
            check_slot(*policy_slot, node_index, slot_count)?;
        }
        CompiledNodeKind::ForEachConcurrentStart {
            input, item_slot, ..
        } => {
            check_slot(*input, node_index, slot_count)?;
            check_slot(*item_slot, node_index, slot_count)?;
        }
        CompiledNodeKind::ConcurrentLaneEnd { result, .. } => {
            if let Some(slot) = result {
                check_slot(*slot, node_index, slot_count)?;
            }
        }
        CompiledNodeKind::TogetherConcurrentStart { .. }
        | CompiledNodeKind::FirstSuccessStart { .. }
        | CompiledNodeKind::ConcurrentGroupJoin { .. } => {}
        CompiledNodeKind::ErrorHandler { error_slot, .. } => {
            if let Some(slot) = error_slot.slot() {
                check_slot(slot, node_index, slot_count)?;
            }
        }
        CompiledNodeKind::Jump { .. } => {}
        _ => {
            return Err(NodeSlotError::Unsupported { node_index });
        }
    }
    Ok(())
}

fn validate_expr_slots(
    expr: &ExprProgram,
    expr_index: usize,
    slot_count: usize,
) -> ValidationResult<()> {
    for op in expr.ops.iter() {
        match op {
            ExprOp::LoadSlot(slot) if slot.as_usize() >= slot_count => {
                return Err(ValidationError::SlotReferenceOutOfRange {
                    slot: slot.as_usize(),
                    slot_count,
                    context: format!("expression {expr_index}"),
                });
            }
            _ => {}
        }
    }
    Ok(())
}

fn check_slot(slot: SlotIdx, node_index: usize, slot_count: usize) -> Result<(), NodeSlotError> {
    if slot.as_usize() >= slot_count {
        return Err(NodeSlotError::SlotReferenceOutOfRange {
            slot: slot.as_usize(),
            slot_count,
            node_index,
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "../gate_09_slots/tests.rs"]
mod tests;
