#![forbid(unsafe_code)]

use super::gate_10_refs::validate_expression_references;
use crate::{ValidationError, ValidationResult};
use std::fmt::{Arguments, Display};
use vb_core::workflow::{CompiledNodeKind, WorkflowParts};

mod flow;
mod values;

// ---------------------------------------------------------------------------
// Gate 10: Node-kind-specific constraints
// ---------------------------------------------------------------------------

/// Validates node-kind-specific constraints that go beyond simple slot bounds
/// checking.
///
/// Gate 10 (correctness): each node kind has specific structural requirements:
/// - `Finish`: result slot exists and is within slot_count
/// - `Choose`: branches reference valid expression indices, otherwise target
///   is a valid step or None
/// - `ChooseSlot`: branches reference valid slots, otherwise target valid
/// - `ForEachStart`: iterator slot and body/done step indices valid
/// - `TogetherStart`: branches and join step indices valid
/// - `ReduceStart`: initial const index within constant pool
/// - `Do` (Action): action_id is valid, input slot in bounds
/// - `SetConst`: const index within constant pool
/// - `EvalExpr`: expression index within expression table
pub fn validate_gate_10_node_kind_specific(parts: &WorkflowParts) -> ValidationResult<()> {
    let limits = Limits {
        slots: usize::from(parts.slot_count),
        consts: parts.constants.len(),
        exprs: parts.expressions.len(),
        nodes: parts.nodes.len(),
        symbols: parts.symbols_count,
    };

    validate_expression_references(parts, limits.consts, parts.accessors.len())?;

    for (node_index, node) in parts.nodes.iter().enumerate() {
        check_node(node_index, &node.kind, parts, limits)?;
    }
    Ok(())
}

/// Index bounds shared by every node-kind check in one workflow.
#[derive(Clone, Copy)]
struct Limits {
    slots: usize,
    consts: usize,
    exprs: usize,
    nodes: usize,
    symbols: u32,
}

fn check_node(
    node_index: usize,
    kind: &CompiledNodeKind,
    parts: &WorkflowParts,
    limits: Limits,
) -> ValidationResult<()> {
    match kind {
        CompiledNodeKind::ForEachConcurrentStart { .. }
        | CompiledNodeKind::TogetherConcurrentStart { .. }
        | CompiledNodeKind::FirstSuccessStart { .. }
        | CompiledNodeKind::ConcurrentLaneEnd { .. }
        | CompiledNodeKind::ConcurrentGroupJoin { .. } => {
            vb_core::workflow::validate_concurrent_node_kind(kind, parts).map_err(|error| {
                ValidationError::NodeKindConstraintViolation {
                    node_index,
                    detail: error.to_string(),
                }
            })
        }
        CompiledNodeKind::Choose { .. }
        | CompiledNodeKind::ChooseSlot { .. }
        | CompiledNodeKind::ForEachStart { .. }
        | CompiledNodeKind::TogetherStart { .. } => flow::check_flow(node_index, kind, limits),
        _ => values::check_values(node_index, kind, limits),
    }
}

/// Fails with `"{what} {value} out of range ({limit_name} {limit})"` unless
/// `value < limit`.
fn ensure_below<T: PartialOrd + Display>(
    node_index: usize,
    value: T,
    limit: T,
    what: Arguments<'_>,
    limit_name: &str,
) -> ValidationResult<()> {
    if value < limit {
        return Ok(());
    }
    Err(ValidationError::NodeKindConstraintViolation {
        node_index,
        detail: format!("{what} {value} out of range ({limit_name} {limit})"),
    })
}
