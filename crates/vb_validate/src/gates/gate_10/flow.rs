#![forbid(unsafe_code)]

use super::{Limits, ensure_below};
use crate::ValidationResult;
use vb_core::workflow::{BranchContinuation, CompiledNodeKind, ExprBranch, SlotBranch};

pub(super) fn check_flow(
    node_index: usize,
    kind: &CompiledNodeKind,
    limits: Limits,
) -> ValidationResult<()> {
    match kind {
        CompiledNodeKind::Choose {
            branches,
            otherwise,
        } => check_expr_branches(node_index, branches, otherwise, limits),
        CompiledNodeKind::ChooseSlot {
            branches,
            otherwise,
        } => check_slot_branches(node_index, branches, otherwise, limits),
        _ => Ok(()),
    }
}

fn check_expr_branches(
    node_index: usize,
    branches: &[ExprBranch],
    otherwise: &BranchContinuation,
    limits: Limits,
) -> ValidationResult<()> {
    for (branch_index, branch) in branches.iter().enumerate() {
        ensure_below(
            node_index,
            branch.condition.as_usize(),
            limits.exprs,
            format_args!("Choose branch {branch_index} expr index"),
            "expr_count",
        )?;
        ensure_below(
            node_index,
            branch.target.as_usize(),
            limits.nodes,
            format_args!("Choose branch {branch_index} target step"),
            "node_count",
        )?;
    }
    check_otherwise(node_index, otherwise, limits.nodes, "Choose")
}

fn check_slot_branches(
    node_index: usize,
    branches: &[SlotBranch],
    otherwise: &BranchContinuation,
    limits: Limits,
) -> ValidationResult<()> {
    for (branch_index, branch) in branches.iter().enumerate() {
        ensure_below(
            node_index,
            branch.condition.as_usize(),
            limits.slots,
            format_args!("ChooseSlot branch {branch_index} condition slot"),
            "slot_count",
        )?;
        ensure_below(
            node_index,
            branch.target.as_usize(),
            limits.nodes,
            format_args!("ChooseSlot branch {branch_index} target step"),
            "node_count",
        )?;
    }
    check_otherwise(node_index, otherwise, limits.nodes, "ChooseSlot")
}

fn check_otherwise(
    node_index: usize,
    otherwise: &BranchContinuation,
    nodes: usize,
    owner: &str,
) -> ValidationResult<()> {
    match otherwise.step() {
        Some(step) => ensure_below(
            node_index,
            step.as_usize(),
            nodes,
            format_args!("{owner} otherwise target step"),
            "node_count",
        ),
        None => Ok(()),
    }
}
