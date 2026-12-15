#![forbid(unsafe_code)]

mod adversarial;
#[cfg(test)]
mod helper_argument_types;

#[allow(unused_imports)]
use crate::ExprError;
use crate::lexer::lex_expr;
use crate::parser::parse_expr;
use crate::typecheck::{ExprType, TypeContext, typecheck_expr};
use proptest::prop_assert_eq;
use proptest::test_runner::TestCaseResult;

#[allow(dead_code)]
fn check(source: &str) -> crate::ExprResult<ExprType> {
    let tokens = lex_expr(source)?;
    let ast = parse_expr(&tokens)?;
    typecheck_expr(&ast, &TypeContext::new())
}

#[test]
fn infers_literal_types() -> TestCaseResult {
    prop_assert_eq!(check("42")?, ExprType::I64);
    prop_assert_eq!(check("true")?, ExprType::Bool);
    prop_assert_eq!(check("null")?, ExprType::Null);
    prop_assert_eq!(check("\"hello\"")?, ExprType::Text);
    prop_assert_eq!(check("3.14")?, ExprType::F64);
    Ok(())
}

#[test]
fn infers_arithmetic_result() -> TestCaseResult {
    prop_assert_eq!(check("1 + 2")?, ExprType::I64);
    Ok(())
}

#[test]
fn infers_comparison_result() -> TestCaseResult {
    prop_assert_eq!(check("1 < 2")?, ExprType::Bool);
    prop_assert_eq!(check("1 == 2")?, ExprType::Bool);
    Ok(())
}

#[test]
fn infers_logical_result() -> TestCaseResult {
    prop_assert_eq!(check("true and false")?, ExprType::Bool);
    prop_assert_eq!(check("true or false")?, ExprType::Bool);
    Ok(())
}

#[test]
fn infers_helper_result() -> TestCaseResult {
    prop_assert_eq!(check("length($x)")?, ExprType::I64);
    prop_assert_eq!(check("empty($x)")?, ExprType::Bool);
    prop_assert_eq!(check("contains($x, $y)")?, ExprType::Bool);
    Ok(())
}

#[test]
fn infers_unary_not() -> TestCaseResult {
    prop_assert_eq!(check("not true")?, ExprType::Bool);
    Ok(())
}

#[test]
fn infers_negation_preserves_type() -> TestCaseResult {
    prop_assert_eq!(check("-42")?, ExprType::I64);
    Ok(())
}

#[test]
fn unknown_type_for_unresolved_reference() -> TestCaseResult {
    prop_assert_eq!(check("$unknown")?, ExprType::Unknown);
    Ok(())
}

#[test]
fn context_resolves_known_variables() -> TestCaseResult {
    let mut ctx = TypeContext::new();
    ctx.add_variable(Box::from("$x"), ExprType::I64);
    let tokens = lex_expr("$x + 1")?;
    let ast = parse_expr(&tokens)?;
    let ty = typecheck_expr(&ast, &ctx)?;
    prop_assert_eq!(ty, ExprType::I64);
    Ok(())
}

#[test]
fn typecheck_expr_validates_numeric_operands() -> TestCaseResult {
    let tokens = lex_expr("1 + 2")?;
    let ast = parse_expr(&tokens)?;
    let ty = typecheck_expr(&ast, &TypeContext::new())?;
    prop_assert_eq!(ty, ExprType::I64);
    Ok(())
}

#[test]
fn typecheck_expr_rejects_string_in_arithmetic() -> TestCaseResult {
    let tokens = lex_expr("\"hello\" + 1")?;
    let ast = parse_expr(&tokens)?;
    let result = typecheck_expr(&ast, &TypeContext::new());
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch".into(),
        }
        .into());
    };
    prop_assert_eq!(expected, "number");
    prop_assert_eq!(found, "text");
    Ok(())
}

#[test]
fn typecheck_expr_validates_boolean_operands_for_logical_ops() -> TestCaseResult {
    let tokens = lex_expr("true and false")?;
    let ast = parse_expr(&tokens)?;
    let ty = typecheck_expr(&ast, &TypeContext::new())?;
    prop_assert_eq!(ty, ExprType::Bool);
    Ok(())
}

#[test]
fn typecheck_expr_rejects_number_in_logical_op() -> TestCaseResult {
    let tokens = lex_expr("1 and 2")?;
    let ast = parse_expr(&tokens)?;
    let result = typecheck_expr(&ast, &TypeContext::new());
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch".into(),
        }
        .into());
    };
    prop_assert_eq!(expected, "boolean");
    prop_assert_eq!(found, "i64");
    Ok(())
}

#[test]
fn infix_binding_power_returns_correct_precedence_for_operators() {
    let (or_bp, _) = crate::lexer::infix_binding_power(crate::lexer::BinaryOp::Or);
    let (and_bp, _) = crate::lexer::infix_binding_power(crate::lexer::BinaryOp::And);
    let (add_bp, _) = crate::lexer::infix_binding_power(crate::lexer::BinaryOp::Add);
    let (mul_bp, _) = crate::lexer::infix_binding_power(crate::lexer::BinaryOp::Mul);
    assert!(
        or_bp < and_bp,
        "or bp ({or_bp}) should be less than and bp ({and_bp})"
    );
    assert!(
        and_bp < add_bp,
        "and bp ({and_bp}) should be less than add bp ({add_bp})"
    );
    assert!(
        add_bp < mul_bp,
        "add bp ({add_bp}) should be less than mul bp ({mul_bp})"
    );
}

#[test]
fn typecheck_expr_validates_negation_on_number() -> TestCaseResult {
    let tokens = lex_expr("-42")?;
    let ast = parse_expr(&tokens)?;
    let ty = typecheck_expr(&ast, &TypeContext::new())?;
    prop_assert_eq!(ty, ExprType::I64);
    Ok(())
}

#[test]
fn typecheck_expr_rejects_negation_on_boolean() -> TestCaseResult {
    let tokens = lex_expr("-true")?;
    let ast = parse_expr(&tokens)?;
    let result = typecheck_expr(&ast, &TypeContext::new());
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch".into(),
        }
        .into());
    };
    prop_assert_eq!(expected, "number");
    prop_assert_eq!(found, "boolean");
    Ok(())
}

#[test]
fn typecheck_expr_infers_helper_return_types() -> TestCaseResult {
    let ty_len = check("length($x)")?;
    prop_assert_eq!(ty_len, ExprType::I64);

    let ty_empty = check("empty($x)")?;
    prop_assert_eq!(ty_empty, ExprType::Bool);

    let ty_contains = check("contains($x, $y)")?;
    prop_assert_eq!(ty_contains, ExprType::Bool);

    let ty_sum = check("sum($x)")?;
    prop_assert_eq!(ty_sum, ExprType::I64);

    let ty_unique = check("unique($x)")?;
    prop_assert_eq!(ty_unique, ExprType::List);

    let ty_merge = check("merge($x, $y)")?;
    prop_assert_eq!(ty_merge, ExprType::Object);
    Ok(())
}

#[test]
fn typecheck_expr_allows_unknown_in_arithmetic_left() -> TestCaseResult {
    let ty = check("$x + 1")?;
    prop_assert_eq!(ty, ExprType::I64);
    Ok(())
}

#[test]
fn coercion_i64_plus_f64_gives_f64() -> TestCaseResult {
    prop_assert_eq!(check("1 + 3.14")?, ExprType::F64);
    Ok(())
}

#[test]
fn coercion_f64_plus_i64_gives_f64() -> TestCaseResult {
    prop_assert_eq!(check("3.14 + 1")?, ExprType::F64);
    Ok(())
}

#[test]
fn coercion_i64_times_f64_gives_f64() -> TestCaseResult {
    prop_assert_eq!(check("2 * 3.14")?, ExprType::F64);
    Ok(())
}

#[test]
fn coercion_i64_minus_f64_gives_f64() -> TestCaseResult {
    prop_assert_eq!(check("10 - 2.5")?, ExprType::F64);
    Ok(())
}

#[test]
fn coercion_i64_div_f64_gives_f64() -> TestCaseResult {
    prop_assert_eq!(check("10 / 3.0")?, ExprType::F64);
    Ok(())
}

#[test]
fn coercion_two_f64s_gives_f64_in_arithmetic() -> TestCaseResult {
    prop_assert_eq!(check("1.5 * 2.0")?, ExprType::F64);
    Ok(())
}

#[test]
fn coercion_unknown_left_with_f64_right_gives_f64() -> TestCaseResult {
    prop_assert_eq!(check("$x + 3.14")?, ExprType::F64);
    Ok(())
}

#[test]
fn coercion_f64_left_with_unknown_right_gives_f64() -> TestCaseResult {
    prop_assert_eq!(check("3.14 + $x")?, ExprType::F64);
    Ok(())
}

#[test]
fn typecheck_expr_rejects_not_on_f64() -> TestCaseResult {
    let tokens = lex_expr("not 3.14")?;
    let ast = parse_expr(&tokens)?;
    let result = typecheck_expr(&ast, &TypeContext::new());
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for not 3.14".into(),
        }
        .into());
    };
    prop_assert_eq!(expected, "boolean");
    prop_assert_eq!(found, "f64");
    Ok(())
}

#[test]
fn typecheck_expr_rejects_negation_on_text() -> TestCaseResult {
    let tokens = lex_expr("-\"hello\"")?;
    let ast = parse_expr(&tokens)?;
    let result = typecheck_expr(&ast, &TypeContext::new());
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for -\"hello\"".into(),
        }
        .into());
    };
    prop_assert_eq!(expected, "number");
    prop_assert_eq!(found, "text");
    Ok(())
}

#[test]
fn typecheck_expr_rejects_negation_on_object_type() -> TestCaseResult {
    let tokens = lex_expr("-merge($x, $y)")?;
    let ast = parse_expr(&tokens)?;
    let result = typecheck_expr(&ast, &TypeContext::new());
    let Err(ExprError::TypeMismatch { expected, .. }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for -merge(..)".into(),
        }
        .into());
    };
    prop_assert_eq!(expected, "number");
    Ok(())
}

#[test]
fn typecontext_lookup_returns_unknown_for_empty_context() {
    let ctx = TypeContext::new();
    assert_eq!(ctx.lookup("$x"), ExprType::Unknown);
    assert_eq!(ctx.lookup("anything"), ExprType::Unknown);
}

#[test]
fn typecontext_lookup_returns_unknown_for_unregistered_variable() {
    let mut ctx = TypeContext::new();
    ctx.add_variable(Box::from("$a"), ExprType::I64);
    assert_eq!(ctx.lookup("$b"), ExprType::Unknown);
}

#[test]
fn typecontext_shadows_earlier_binding_with_later() {
    let mut ctx = TypeContext::new();
    ctx.add_variable(Box::from("$x"), ExprType::I64);
    ctx.add_variable(Box::from("$x"), ExprType::Text);
    assert_eq!(ctx.lookup("$x"), ExprType::Text);
}

#[test]
fn typecontext_preserves_multiple_distinct_variables() {
    let mut ctx = TypeContext::new();
    ctx.add_variable(Box::from("$a"), ExprType::I64);
    ctx.add_variable(Box::from("$b"), ExprType::Text);
    ctx.add_variable(Box::from("$c"), ExprType::Bool);
    assert_eq!(ctx.lookup("$a"), ExprType::I64);
    assert_eq!(ctx.lookup("$b"), ExprType::Text);
    assert_eq!(ctx.lookup("$c"), ExprType::Bool);
}

#[test]
fn typecontext_default_is_empty() {
    let ctx = TypeContext::default();
    assert_eq!(ctx.lookup("$x"), ExprType::Unknown);
}

#[test]
fn typecheck_expr_allows_f64_in_comparison() -> TestCaseResult {
    prop_assert_eq!(check("3.14 < 2.71")?, ExprType::Bool);
    Ok(())
}

#[test]
fn typecheck_expr_allows_mixed_i64_f64_in_comparison() -> TestCaseResult {
    prop_assert_eq!(check("1 < 3.14")?, ExprType::Bool);
    prop_assert_eq!(check("3.14 >= 1")?, ExprType::Bool);
    Ok(())
}

#[test]
fn typecheck_expr_rejects_text_in_comparison() -> TestCaseResult {
    let tokens = lex_expr("\"hello\" < 1")?;
    let ast = parse_expr(&tokens)?;
    let result = typecheck_expr(&ast, &TypeContext::new());
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for \"hello\" < 1".into(),
        }
        .into());
    };
    prop_assert_eq!(expected, "number");
    prop_assert_eq!(found, "text");
    Ok(())
}

#[test]
fn typecheck_expr_rejects_text_in_greater_than_or_equal() -> TestCaseResult {
    let tokens = lex_expr("1 >= \"world\"")?;
    let ast = parse_expr(&tokens)?;
    let result = typecheck_expr(&ast, &TypeContext::new());
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for 1 >= \"world\"".into(),
        }
        .into());
    };
    prop_assert_eq!(expected, "number");
    prop_assert_eq!(found, "text");
    Ok(())
}

#[test]
fn typecheck_expr_rejects_non_bool_right_in_or() -> TestCaseResult {
    let tokens = lex_expr("true or 1")?;
    let ast = parse_expr(&tokens)?;
    let result = typecheck_expr(&ast, &TypeContext::new());
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for true or 1".into(),
        }
        .into());
    };
    prop_assert_eq!(expected, "boolean");
    prop_assert_eq!(found, "i64");
    Ok(())
}

#[test]
fn typecheck_expr_rejects_non_bool_left_in_and() -> TestCaseResult {
    let tokens = lex_expr("1 and true")?;
    let ast = parse_expr(&tokens)?;
    let result = typecheck_expr(&ast, &TypeContext::new());
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for 1 and true".into(),
        }
        .into());
    };
    prop_assert_eq!(expected, "boolean");
    prop_assert_eq!(found, "i64");
    Ok(())
}

#[test]
fn typecheck_expr_allows_eq_with_null_and_number() -> TestCaseResult {
    prop_assert_eq!(check("null == 1")?, ExprType::Bool);
    Ok(())
}

#[test]
fn typecheck_expr_allows_neq_with_text_and_number() -> TestCaseResult {
    prop_assert_eq!(check("\"hello\" != 42")?, ExprType::Bool);
    Ok(())
}

#[test]
fn typecheck_expr_allows_eq_with_different_numeric_types() -> TestCaseResult {
    prop_assert_eq!(check("1 == 3.14")?, ExprType::Bool);
    Ok(())
}

#[test]
fn typecheck_expr_allows_neq_with_bool_and_text() -> TestCaseResult {
    prop_assert_eq!(check("true != \"hello\"")?, ExprType::Bool);
    Ok(())
}

#[test]
fn typecheck_expr_allows_unknown_in_comparison_both_sides() -> TestCaseResult {
    prop_assert_eq!(check("$x < $y")?, ExprType::Bool);
    Ok(())
}

#[test]
fn typecheck_expr_allows_unknown_in_logical_or() -> TestCaseResult {
    prop_assert_eq!(check("$x or $y")?, ExprType::Bool);
    Ok(())
}

#[test]
fn typecheck_expr_allows_unknown_with_f64_in_arithmetic_result() -> TestCaseResult {
    prop_assert_eq!(check("$x + 2.5")?, ExprType::F64);
    Ok(())
}

#[test]
fn typecheck_expr_infers_boolean_helpers_extended() -> TestCaseResult {
    prop_assert_eq!(check("starts_with($x, $y)")?, ExprType::Bool);
    prop_assert_eq!(check("ends_with($x, $y)")?, ExprType::Bool);
    prop_assert_eq!(check("has($x, $y)")?, ExprType::Bool);
    prop_assert_eq!(check("exists($x)")?, ExprType::Bool);
    Ok(())
}

#[test]
fn typecheck_expr_infers_count_as_i64() -> TestCaseResult {
    prop_assert_eq!(check("count($x)")?, ExprType::I64);
    Ok(())
}

#[test]
fn typecheck_expr_infers_append_as_list() -> TestCaseResult {
    prop_assert_eq!(check("append($x, $y)")?, ExprType::List);
    Ok(())
}

#[test]
fn typecheck_expr_infers_append_if_as_list() -> TestCaseResult {
    prop_assert_eq!(check("append_if($x, $y, true)")?, ExprType::List);
    Ok(())
}

#[test]
fn typecheck_expr_propagates_type_error_from_helper_arg() -> TestCaseResult {
    let tokens = lex_expr("sum(\"hello\" + 1)")?;
    let ast = parse_expr(&tokens)?;
    let result = typecheck_expr(&ast, &TypeContext::new());
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch in sum arg".into(),
        }
        .into());
    };
    prop_assert_eq!(expected, "number");
    prop_assert_eq!(found, "text");
    Ok(())
}

#[test]
fn typecheck_expr_rejects_sum_boolean_with_exact_mismatch() -> TestCaseResult {
    let tokens = lex_expr("sum(true)")?;
    let ast = parse_expr(&tokens)?;
    let result = typecheck_expr(&ast, &TypeContext::new());
    let Err(ExprError::TypeMismatch { expected, found }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected TypeMismatch for sum(true)".into(),
        }
        .into());
    };
    prop_assert_eq!(expected, "list");
    prop_assert_eq!(found, "boolean");
    Ok(())
}

#[test]
fn typecheck_expr_infers_nested_arithmetic_result() -> TestCaseResult {
    prop_assert_eq!(check("1 + 2 * 3")?, ExprType::I64);
    Ok(())
}

#[test]
fn typecheck_expr_infers_deeply_nested_coercion() -> TestCaseResult {
    prop_assert_eq!(check("1 + 2 * 3.14")?, ExprType::F64);
    Ok(())
}

#[test]
fn typecheck_expr_infers_nested_logical_with_comparison() -> TestCaseResult {
    prop_assert_eq!(check("1 < 2 and 3 > 0")?, ExprType::Bool);
    Ok(())
}

#[test]
fn typecheck_expr_infers_negation_on_f64_preserves_type() -> TestCaseResult {
    prop_assert_eq!(check("-3.14")?, ExprType::F64);
    Ok(())
}

#[test]
fn typecheck_expr_infers_merge_as_object() -> TestCaseResult {
    prop_assert_eq!(check("merge($x, $y)")?, ExprType::Object);
    Ok(())
}

#[test]
fn typecheck_expr_infers_unique_as_list() -> TestCaseResult {
    prop_assert_eq!(check("unique($x)")?, ExprType::List);
    Ok(())
}
