use super::{MAX_LOWER_DEPTH, MAX_OPS, ReferenceResolver, push_constant, push_op};
use crate::lexer::{BinaryOp, UnaryOp};
use crate::parser::{ExprAst, ExprHelper, ExprLiteral};
use crate::{ExprError, ExprResult};
use vb_core::{ConstValue, ExprOp};

pub(super) fn lower_expr(
    expr: &ExprAst,
    constants: &mut Vec<ConstValue>,
    ops: &mut Vec<ExprOp>,
    resolver: &impl ReferenceResolver,
    depth: usize,
) -> ExprResult<()> {
    if depth > MAX_LOWER_DEPTH {
        return Err(ExprError::ParseDepthExceeded {
            max: MAX_LOWER_DEPTH,
        });
    }
    match expr {
        ExprAst::Literal(lit) => lower_literal(lit, constants, ops),
        ExprAst::Reference(reference) => lower_reference(reference, ops, resolver),
        ExprAst::Unary { op, expr: inner } => {
            lower_unary(*op, inner, constants, ops, resolver, depth)
        }
        ExprAst::Binary { op, left, right } => {
            lower_binary(*op, left, right, constants, ops, resolver, depth)
        }
        ExprAst::Helper { name, args } => {
            lower_helper(*name, args, constants, ops, resolver, depth)
        }
    }
}

fn lower_literal(
    lit: &ExprLiteral,
    constants: &mut Vec<ConstValue>,
    ops: &mut Vec<ExprOp>,
) -> ExprResult<()> {
    let value = literal_to_const(lit)?;
    let idx = push_constant(value, constants)?;
    push_op(ops, ExprOp::LoadConst(idx))
}

fn literal_to_const(lit: &ExprLiteral) -> ExprResult<ConstValue> {
    match lit {
        ExprLiteral::Null => Ok(ConstValue::Null),
        ExprLiteral::Bool(v) => Ok(ConstValue::Bool(*v)),
        ExprLiteral::I64(v) => Ok(ConstValue::I64(*v)),
        ExprLiteral::Text(_) => Err(ExprError::UnsupportedLiteral {
            literal: "text".into(),
        }),
        ExprLiteral::F64(v) => Ok(ConstValue::F64(*v)),
    }
}

fn lower_reference(
    reference: &str,
    ops: &mut Vec<ExprOp>,
    resolver: &impl ReferenceResolver,
) -> ExprResult<()> {
    if let Some(slot) = resolver.resolve_reference(reference) {
        push_op(ops, ExprOp::LoadSlot(slot))
    } else {
        Err(ExprError::InvalidReference {
            reference: reference.into(),
        })
    }
}

fn lower_unary(
    op: UnaryOp,
    inner: &ExprAst,
    constants: &mut Vec<ConstValue>,
    ops: &mut Vec<ExprOp>,
    resolver: &impl ReferenceResolver,
    depth: usize,
) -> ExprResult<()> {
    match op {
        UnaryOp::Not => {
            lower_expr(inner, constants, ops, resolver, depth.saturating_add(1))?;
            push_op(ops, ExprOp::Not)
        }
        UnaryOp::Neg => lower_negation(inner, constants, ops, resolver, depth),
    }
}

fn lower_negation(
    inner: &ExprAst,
    constants: &mut Vec<ConstValue>,
    ops: &mut Vec<ExprOp>,
    resolver: &impl ReferenceResolver,
    depth: usize,
) -> ExprResult<()> {
    let negative_one = push_constant(ConstValue::I64(-1), constants)?;
    push_op(ops, ExprOp::LoadConst(negative_one))?;
    lower_expr(inner, constants, ops, resolver, depth.saturating_add(1))?;
    push_op(ops, ExprOp::Mul)
}

fn lower_binary(
    op: BinaryOp,
    left: &ExprAst,
    right: &ExprAst,
    constants: &mut Vec<ConstValue>,
    ops: &mut Vec<ExprOp>,
    resolver: &impl ReferenceResolver,
    depth: usize,
) -> ExprResult<()> {
    let next_depth = depth.saturating_add(1);
    lower_expr(left, constants, ops, resolver, next_depth)?;
    lower_expr(right, constants, ops, resolver, next_depth)?;
    push_op(ops, binary_op(op))
}

fn lower_helper(
    name: ExprHelper,
    args: &[ExprAst],
    constants: &mut Vec<ConstValue>,
    ops: &mut Vec<ExprOp>,
    resolver: &impl ReferenceResolver,
    depth: usize,
) -> ExprResult<()> {
    let next_depth = depth.saturating_add(1);
    for arg in args {
        lower_expr(arg, constants, ops, resolver, next_depth)?;
    }
    push_op(ops, helper_op(name))
}

const fn binary_op(op: BinaryOp) -> ExprOp {
    match op {
        BinaryOp::Or => ExprOp::Or,
        BinaryOp::And => ExprOp::And,
        BinaryOp::Eq => ExprOp::Eq,
        BinaryOp::NotEq => ExprOp::NotEq,
        BinaryOp::Lt => ExprOp::Lt,
        BinaryOp::Lte => ExprOp::Lte,
        BinaryOp::Gt => ExprOp::Gt,
        BinaryOp::Gte => ExprOp::Gte,
        BinaryOp::Add => ExprOp::Add,
        BinaryOp::Sub => ExprOp::Sub,
        BinaryOp::Mul => ExprOp::Mul,
        BinaryOp::Div => ExprOp::Div,
    }
}

const fn helper_op(helper: ExprHelper) -> ExprOp {
    match helper {
        ExprHelper::Contains => ExprOp::Contains,
        ExprHelper::StartsWith => ExprOp::StartsWith,
        ExprHelper::EndsWith => ExprOp::EndsWith,
        ExprHelper::Has => ExprOp::Has,
        ExprHelper::Exists => ExprOp::Exists,
        ExprHelper::Length => ExprOp::Length,
        ExprHelper::Empty => ExprOp::Empty,
        ExprHelper::Append => ExprOp::Append,
        ExprHelper::AppendIf => ExprOp::AppendIf,
        ExprHelper::Merge => ExprOp::Merge,
        ExprHelper::Sum => ExprOp::Sum,
        ExprHelper::Count => ExprOp::Count,
        ExprHelper::Unique => ExprOp::Unique,
    }
}

pub(super) fn validate_op_count(ops: &[ExprOp]) -> ExprResult<()> {
    if ops.len() > MAX_OPS {
        Err(ExprError::BytecodeTooLong {
            len: ops.len(),
            max: MAX_OPS,
        })
    } else {
        Ok(())
    }
}
