#![forbid(unsafe_code)]
//! Expression tree lowering to bytecode operations.

use super::ExpressionReferenceResolver;
use crate::CompileError;
use crate::expression::{BinaryOp, ExpressionHelper, ExpressionLiteral, ParsedExpression, UnaryOp};
use vb_core::limits::{MAX_CONSTANTS, MAX_EXPRESSION_OPS};
use vb_core::{ConstIdx, ConstValue, CoreError, ExprOp, WorkflowError};

const MAX_LOWER_DEPTH: usize = 256;

pub(super) fn lower_expr(
    expression: &ParsedExpression,
    constants: &mut Vec<ConstValue>,
    ops: &mut Vec<ExprOp>,
    resolver: &mut impl ExpressionReferenceResolver,
) -> Result<(), CompileError> {
    lower_expr_depth(expression, constants, ops, resolver, 0)
}

fn lower_expr_depth(
    expression: &ParsedExpression,
    constants: &mut Vec<ConstValue>,
    ops: &mut Vec<ExprOp>,
    resolver: &mut impl ExpressionReferenceResolver,
    depth: usize,
) -> Result<(), CompileError> {
    if depth > MAX_LOWER_DEPTH {
        return Err(CompileError::ExpressionLimitExceeded {
            expression: Box::from("<ast>"),
            limit: "lowering depth",
            max: MAX_LOWER_DEPTH,
        });
    }
    let next_depth = depth.saturating_add(1);
    match expression {
        ParsedExpression::Literal(literal) => lower_literal(literal, constants, ops, resolver),
        ParsedExpression::Unary { op, expr } => {
            lower_unary(*op, expr, constants, ops, resolver, next_depth)
        }
        ParsedExpression::Binary { op, left, right } => {
            lower_binary(*op, left, right, constants, ops, resolver, next_depth)
        }
        ParsedExpression::HelperCall { name, args } => {
            lower_helper(*name, args, constants, ops, resolver, next_depth)
        }
        ParsedExpression::Reference(reference) => lower_reference(reference, ops, resolver),
    }
}

fn push_op(ops: &mut Vec<ExprOp>, op: ExprOp) -> Result<(), CompileError> {
    if ops.len() >= MAX_EXPRESSION_OPS {
        return Err(CompileError::Workflow(WorkflowError::Expression(
            CoreError::ResourceLimitExceeded {
                resource: "expression ops",
            },
        )));
    }
    ops.push(op);
    Ok(())
}

fn lower_reference(
    reference: &str,
    ops: &mut Vec<ExprOp>,
    resolver: &mut impl ExpressionReferenceResolver,
) -> Result<(), CompileError> {
    push_op(ops, resolver.resolve_reference(reference)?)
}

fn lower_literal(
    literal: &ExpressionLiteral,
    constants: &mut Vec<ConstValue>,
    ops: &mut Vec<ExprOp>,
    resolver: &mut impl ExpressionReferenceResolver,
) -> Result<(), CompileError> {
    let value = match literal {
        ExpressionLiteral::Null => ConstValue::Null,
        ExpressionLiteral::Bool(value) => ConstValue::Bool(*value),
        ExpressionLiteral::I64(value) => ConstValue::I64(*value),
        ExpressionLiteral::F64(value) => ConstValue::F64(*value),
        ExpressionLiteral::Text(text) => ConstValue::Symbol(resolver.resolve_text(text)?),
    };
    let constant = push_expression_constant(value, constants)?;
    push_op(ops, ExprOp::LoadConst(constant))
}

fn lower_unary(
    op: UnaryOp,
    expr: &ParsedExpression,
    constants: &mut Vec<ConstValue>,
    ops: &mut Vec<ExprOp>,
    resolver: &mut impl ExpressionReferenceResolver,
    depth: usize,
) -> Result<(), CompileError> {
    match op {
        UnaryOp::Not => {
            lower_expr_depth(expr, constants, ops, resolver, depth)?;
            push_op(ops, ExprOp::Not)
        }
        UnaryOp::Neg => lower_numeric_negation(expr, constants, ops, resolver, depth),
    }
}

fn lower_numeric_negation(
    expr: &ParsedExpression,
    constants: &mut Vec<ConstValue>,
    ops: &mut Vec<ExprOp>,
    resolver: &mut impl ExpressionReferenceResolver,
    depth: usize,
) -> Result<(), CompileError> {
    let negative_one = push_expression_constant(ConstValue::I64(-1), constants)?;
    push_op(ops, ExprOp::LoadConst(negative_one))?;
    lower_expr_depth(expr, constants, ops, resolver, depth)?;
    push_op(ops, ExprOp::Mul)
}

fn lower_binary(
    op: BinaryOp,
    left: &ParsedExpression,
    right: &ParsedExpression,
    constants: &mut Vec<ConstValue>,
    ops: &mut Vec<ExprOp>,
    resolver: &mut impl ExpressionReferenceResolver,
    depth: usize,
) -> Result<(), CompileError> {
    lower_expr_depth(left, constants, ops, resolver, depth)?;
    lower_expr_depth(right, constants, ops, resolver, depth)?;
    push_op(ops, binary_op(op))
}

fn lower_helper(
    name: ExpressionHelper,
    args: &[ParsedExpression],
    constants: &mut Vec<ConstValue>,
    ops: &mut Vec<ExprOp>,
    resolver: &mut impl ExpressionReferenceResolver,
    depth: usize,
) -> Result<(), CompileError> {
    validate_helper_arity(name, args.len())?;
    for arg in args {
        lower_expr_depth(arg, constants, ops, resolver, depth)?;
    }
    push_op(ops, helper_op(name))
}

fn push_expression_constant(
    value: ConstValue,
    constants: &mut Vec<ConstValue>,
) -> Result<ConstIdx, CompileError> {
    if constants.len() >= MAX_CONSTANTS {
        return Err(CompileError::Workflow(WorkflowError::ConstOutOfBounds {
            constant: ConstIdx::new(u16::MAX),
        }));
    }
    let index = u16::try_from(constants.len()).map_err(|_| {
        CompileError::Workflow(WorkflowError::ConstOutOfBounds {
            constant: ConstIdx::new(u16::MAX),
        })
    })?;
    constants.push(value);
    Ok(ConstIdx::new(index))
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

const fn helper_op(helper: ExpressionHelper) -> ExprOp {
    match helper {
        ExpressionHelper::Contains => ExprOp::Contains,
        ExpressionHelper::StartsWith => ExprOp::StartsWith,
        ExpressionHelper::EndsWith => ExprOp::EndsWith,
        ExpressionHelper::Has => ExprOp::Has,
        ExpressionHelper::Exists => ExprOp::Exists,
        ExpressionHelper::Length => ExprOp::Length,
        ExpressionHelper::Empty => ExprOp::Empty,
        ExpressionHelper::Append => ExprOp::Append,
        ExpressionHelper::AppendIf => ExprOp::AppendIf,
        ExpressionHelper::Merge => ExprOp::Merge,
        ExpressionHelper::Sum => ExprOp::Sum,
        ExpressionHelper::Count => ExprOp::Count,
        ExpressionHelper::Unique => ExprOp::Unique,
    }
}

fn validate_helper_arity(helper: ExpressionHelper, actual: usize) -> Result<(), CompileError> {
    let expected = helper_arity(helper);
    if actual == expected {
        Ok(())
    } else {
        Err(CompileError::ExpressionHelperArity {
            helper: helper_name(helper),
            expected,
            actual,
        })
    }
}

const fn helper_arity(helper: ExpressionHelper) -> usize {
    match helper {
        ExpressionHelper::Exists
        | ExpressionHelper::Length
        | ExpressionHelper::Empty
        | ExpressionHelper::Sum
        | ExpressionHelper::Count
        | ExpressionHelper::Unique => 1,
        ExpressionHelper::AppendIf => 3,
        _ => 2,
    }
}

const fn helper_name(helper: ExpressionHelper) -> &'static str {
    match helper {
        ExpressionHelper::Contains => "contains",
        ExpressionHelper::StartsWith => "starts_with",
        ExpressionHelper::EndsWith => "ends_with",
        ExpressionHelper::Has => "has",
        ExpressionHelper::Exists => "exists",
        ExpressionHelper::Length => "length",
        ExpressionHelper::Empty => "empty",
        ExpressionHelper::Append => "append",
        ExpressionHelper::AppendIf => "append_if",
        ExpressionHelper::Merge => "merge",
        ExpressionHelper::Sum => "sum",
        ExpressionHelper::Count => "count",
        ExpressionHelper::Unique => "unique",
    }
}
