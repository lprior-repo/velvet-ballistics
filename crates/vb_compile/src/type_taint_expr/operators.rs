use super::super::{CompileError, Facts, ValueFact, ValueType};
use super::parsed_expression_fact;
use crate::expression::{BinaryOp, ExpressionHelper, ParsedExpression, UnaryOp};
use vb_validate::type_taint::Taint;

pub(super) fn unary_fact(
    op: UnaryOp,
    expr: &ParsedExpression,
    facts: &Facts<'_>,
    field: &'static str,
    depth: usize,
) -> Result<ValueFact, CompileError> {
    let inner = parsed_expression_fact(expr, facts, field, depth)?;
    match op {
        UnaryOp::Not => typed_unary_fact(inner, ValueType::Boolean, field),
        UnaryOp::Neg => typed_unary_fact(inner, ValueType::Number, field),
    }
}

fn typed_unary_fact(
    fact: ValueFact,
    expected: ValueType,
    field: &'static str,
) -> Result<ValueFact, CompileError> {
    if matches_type(fact.value_type, expected) {
        Ok(ValueFact {
            value_type: expected,
            taint: fact.taint,
        })
    } else {
        Err(type_mismatch(field, expected, fact.value_type))
    }
}

pub(super) fn binary_fact(
    op: BinaryOp,
    left: &ParsedExpression,
    right: &ParsedExpression,
    facts: &Facts<'_>,
    field: &'static str,
    depth: usize,
) -> Result<ValueFact, CompileError> {
    let left = parsed_expression_fact(left, facts, field, depth)?;
    let right = parsed_expression_fact(right, facts, field, depth)?;
    match op {
        BinaryOp::Or | BinaryOp::And => typed_binary_fact(left, right, ValueType::Boolean, field),
        BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div => {
            typed_binary_fact(left, right, ValueType::Number, field)
        }
        _ => Ok(ValueFact {
            value_type: ValueType::Boolean,
            taint: left.merge(right).taint,
        }),
    }
}

pub(super) fn helper_fact(
    name: ExpressionHelper,
    args: &[ParsedExpression],
    facts: &Facts<'_>,
    field: &'static str,
    depth: usize,
) -> Result<ValueFact, CompileError> {
    let taint = helper_taint(args, facts, field, depth)?;
    Ok(ValueFact {
        value_type: helper_type(name),
        taint,
    })
}

fn helper_taint(
    args: &[ParsedExpression],
    facts: &Facts<'_>,
    field: &'static str,
    depth: usize,
) -> Result<Taint, CompileError> {
    let mut taint = Taint::Clean;
    for arg in args {
        taint = taint.merge(parsed_expression_fact(arg, facts, field, depth)?.taint);
    }
    Ok(taint)
}

fn helper_type(name: ExpressionHelper) -> ValueType {
    match name {
        ExpressionHelper::Contains
        | ExpressionHelper::StartsWith
        | ExpressionHelper::EndsWith
        | ExpressionHelper::Has
        | ExpressionHelper::Exists
        | ExpressionHelper::Empty => ValueType::Boolean,
        ExpressionHelper::Length | ExpressionHelper::Sum | ExpressionHelper::Count => {
            ValueType::Number
        }
        ExpressionHelper::Append | ExpressionHelper::AppendIf | ExpressionHelper::Unique => {
            ValueType::List
        }
        ExpressionHelper::Merge => ValueType::Object,
    }
}

fn typed_binary_fact(
    left: ValueFact,
    right: ValueFact,
    expected: ValueType,
    field: &'static str,
) -> Result<ValueFact, CompileError> {
    if matches_type(left.value_type, expected) && matches_type(right.value_type, expected) {
        Ok(ValueFact {
            value_type: expected,
            taint: left.merge(right).taint,
        })
    } else {
        Err(type_mismatch(
            field,
            expected,
            first_mismatch(left, right, expected),
        ))
    }
}

fn first_mismatch(left: ValueFact, right: ValueFact, expected: ValueType) -> ValueType {
    if matches_type(left.value_type, expected) {
        right.value_type
    } else {
        left.value_type
    }
}

fn matches_type(actual: ValueType, expected: ValueType) -> bool {
    matches!(actual, ValueType::Any) || actual == expected
}

fn type_mismatch(field: &'static str, expected: ValueType, found: ValueType) -> CompileError {
    CompileError::TypeMismatch {
        field,
        expected: expected.as_str(),
        found: found.as_str(),
    }
}
