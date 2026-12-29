#![forbid(unsafe_code)]

use super::gate_10_refs::validate_expression_references;
use crate::{ValidationError, ValidationResult};
use std::fmt::{Arguments, Display};
use vb_core::workflow::{CompiledNodeKind, WorkflowParts};

mod flow;
mod start;
pub(crate) mod values;

pub fn validate_gate_10_node_kind_specific(parts: &WorkflowParts) -> ValidationResult<()> {
    let limits = Limits::from(parts);

    validate_expression_references(parts, limits.consts, parts.accessors.len())?;

    for (node_index, node) in parts.nodes.iter().enumerate() {
        check_node(node_index, &node.kind, parts, limits)?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) struct Limits {
    pub(crate) slots: usize,
    pub(crate) consts: usize,
    pub(crate) exprs: usize,
    pub(crate) nodes: usize,
    pub(crate) symbols: u32,
}

impl From<&WorkflowParts> for Limits {
    fn from(parts: &WorkflowParts) -> Self {
        Self {
            slots: usize::from(parts.slot_count),
            consts: parts.constants.len(),
            exprs: parts.expressions.len(),
            nodes: parts.nodes.len(),
            symbols: parts.symbols_count,
        }
    }
}
pub(crate) use start::check as check_start;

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
        CompiledNodeKind::Choose { .. } | CompiledNodeKind::ChooseSlot { .. } => {
            flow::check_flow(node_index, kind, limits)
        }
        CompiledNodeKind::ForEachStart { .. }
        | CompiledNodeKind::TogetherStart { .. }
        | CompiledNodeKind::ReduceStart { .. }
        | CompiledNodeKind::CollectStart { .. } => {
            check_start(kind, limits).map_err(|error| error.diagnostic(node_index))
        }
        _ => values::check_values(node_index, kind, limits),
    }
}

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

#[cfg(test)]
#[path = "../gate_10_node/tests.rs"]
mod tests;
