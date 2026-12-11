#![forbid(unsafe_code)]
use super::{CompileError, Facts, ValueFact, ValueType};
use crate::ast::AstExpression;
use crate::expression::{ExpressionLiteral, ParsedExpression};

use value::reference_fact;

const MAX_TYPE_TAINT_DEPTH: usize = 256;

pub(super) fn validate_condition(
    expression: &AstExpression,
    facts: &Facts<'_>,
) -> Result<(), CompileError> {
    let fact = expression_fact(expression, facts, "choose.condition")?;
    if matches!(fact.value_type, ValueType::Boolean | ValueType::Any) {
        Ok(())
    } else {
        Err(CompileError::TypeMismatch {
            field: "choose.condition",
            expected: "boolean",
            found: fact.value_type.as_str(),
        })
    }
}

pub(super) fn validate_public_result(
    expression: &AstExpression,
    facts: &Facts<'_>,
) -> Result<(), CompileError> {
    // Section 47: No rejection of Secret or DerivedFromSecret results in Finish.
    // Taint is tracked but does not cause rejection.
    let _fact = expression_fact(expression, facts, "finish.result")?;
    Ok(())
}

fn expression_fact(
    expression: &AstExpression,
    facts: &Facts<'_>,
    field: &'static str,
) -> Result<ValueFact, CompileError> {
    match expression {
        AstExpression::Slot(slot) => facts.read_slot(slot.as_usize(), field),
        AstExpression::Reference(reference) => Ok(reference_fact(reference, Some(facts))),
        AstExpression::Parsed(expression) => parsed_expression_fact(expression, facts, field, 0),
        AstExpression::Literal(value) => Ok(value_fact(value, Some(facts))),
    }
}

fn parsed_expression_fact(
    expression: &ParsedExpression,
    facts: &Facts<'_>,
    field: &'static str,
    depth: usize,
) -> Result<ValueFact, CompileError> {
    if depth > MAX_TYPE_TAINT_DEPTH {
        return Err(CompileError::ExpressionLimitExceeded {
            expression: Box::from(field),
            limit: "type-check depth",
            max: MAX_TYPE_TAINT_DEPTH,
        });
    }
    let next_depth = depth.saturating_add(1);
    match expression {
        ParsedExpression::Literal(value) => Ok(expression_literal_fact(value)),
        ParsedExpression::Reference(reference) => Ok(reference_fact(reference, Some(facts))),
        ParsedExpression::Unary { op, expr } => unary_fact(*op, expr, facts, field, next_depth),
        ParsedExpression::Binary { op, left, right } => {
            binary_fact(*op, left, right, facts, field, next_depth)
        }
        ParsedExpression::HelperCall { name, args } => {
            helper_fact(*name, args, facts, field, next_depth)
        }
    }
}

fn expression_literal_fact(value: &ExpressionLiteral) -> ValueFact {
    match value {
        ExpressionLiteral::Null => ValueFact::clean(ValueType::Null),
        ExpressionLiteral::Bool(_) => ValueFact::clean(ValueType::Boolean),
        ExpressionLiteral::I64(_) => ValueFact::clean(ValueType::Number),
        ExpressionLiteral::F64(_) => ValueFact::clean(ValueType::Number),
        ExpressionLiteral::Text(_) => ValueFact::clean(ValueType::Text),
    }
}

#[path = "type_taint_expr/operators.rs"]
mod operators;
use operators::{binary_fact, helper_fact, unary_fact};
#[path = "type_taint_expr/value.rs"]
mod value;
pub(super) use value::{optional_object_fact, value_fact};
