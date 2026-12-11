#![forbid(unsafe_code)]

//! Gate 10 checks for scalar index references: constants, expressions, slots,
//! action ids, object/list fields, and jump targets.

use super::{Limits, ensure_below};
use crate::{ValidationError, ValidationResult};
use vb_core::ids::{ActionId, SlotIdx, SymbolId};
use vb_core::workflow::CompiledNodeKind;

pub(super) fn check_values(
    node_index: usize,
    kind: &CompiledNodeKind,
    limits: Limits,
) -> ValidationResult<()> {
    match kind {
        CompiledNodeKind::Finish { result } => ensure_below(
            node_index,
            result.as_usize(),
            limits.slots,
            format_args!("Finish result slot"),
            "slot_count",
        ),
        CompiledNodeKind::SetConst { value } => ensure_below(
            node_index,
            value.as_usize(),
            limits.consts,
            format_args!("SetConst value index"),
            "const_count",
        ),
        CompiledNodeKind::ReduceStart { initial, .. } => ensure_below(
            node_index,
            initial.as_usize(),
            limits.consts,
            format_args!("ReduceStart initial const index"),
            "const_count",
        ),
        CompiledNodeKind::EvalExpr { expr } => ensure_below(
            node_index,
            expr.as_usize(),
            limits.exprs,
            format_args!("EvalExpr expr index"),
            "expr_count",
        ),
        CompiledNodeKind::Do { action, input } => check_do(node_index, action, input, limits),
        CompiledNodeKind::BuildObject { fields } => check_build_object(node_index, fields, limits),
        CompiledNodeKind::BuildList { items } => check_build_list(node_index, items, limits),
        CompiledNodeKind::Jump { target } => ensure_below(
            node_index,
            target.as_usize(),
            limits.nodes,
            format_args!("Jump target step"),
            "node_count",
        ),
        _ => Ok(()),
    }
}

fn check_do(
    node_index: usize,
    action: &ActionId,
    input: &SlotIdx,
    limits: Limits,
) -> ValidationResult<()> {
    ensure_below(
        node_index,
        input.as_usize(),
        limits.slots,
        format_args!("Do input slot"),
        "slot_count",
    )?;
    // Action ID must be valid (non-sentinel).
    if action.get() == u16::MAX {
        return Err(ValidationError::NodeKindConstraintViolation {
            node_index,
            detail: String::from("Do action_id is sentinel value u16::MAX"),
        });
    }
    Ok(())
}

fn check_build_object(
    node_index: usize,
    fields: &[(SymbolId, SlotIdx)],
    limits: Limits,
) -> ValidationResult<()> {
    for (field_index, (symbol, slot)) in fields.iter().enumerate() {
        ensure_below(
            node_index,
            symbol.get(),
            limits.symbols,
            format_args!("BuildObject field {field_index} symbol"),
            "symbols_count",
        )?;
        ensure_below(
            node_index,
            slot.as_usize(),
            limits.slots,
            format_args!("BuildObject field {field_index} slot"),
            "slot_count",
        )?;
    }
    Ok(())
}

fn check_build_list(node_index: usize, items: &[SlotIdx], limits: Limits) -> ValidationResult<()> {
    for (item_index, slot) in items.iter().enumerate() {
        ensure_below(
            node_index,
            slot.as_usize(),
            limits.slots,
            format_args!("BuildList item {item_index} slot"),
            "slot_count",
        )?;
    }
    Ok(())
}
