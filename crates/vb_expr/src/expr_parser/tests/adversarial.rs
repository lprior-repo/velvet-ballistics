#![forbid(unsafe_code)]
#![allow(dead_code, unused_imports)]

use crate::ExprError;
use crate::lexer::{BinaryOp, UnaryOp};
use crate::parser::{ExprAst, ExprHelper, ExprLiteral};
use proptest::prop_assert;
use proptest::prop_assert_eq;
use proptest::test_runner::TestCaseError;
use proptest::test_runner::TestCaseResult;

use super::{as_binary, as_helper, as_unary, parse};

#[test]
fn parse_expr_chained_unary_not_true() -> TestCaseResult {
    let expr = parse("not not not not true")?;
    let (op1, inner1) = as_unary(&expr)?;
    prop_assert_eq!(op1, UnaryOp::Not);
    let (op2, inner2) = as_unary(inner1)?;
    prop_assert_eq!(op2, UnaryOp::Not);
    let (op3, inner3) = as_unary(inner2)?;
    prop_assert_eq!(op3, UnaryOp::Not);
    let (op4, inner4) = as_unary(inner3)?;
    prop_assert_eq!(op4, UnaryOp::Not);
    prop_assert_eq!(inner4, &ExprAst::Literal(ExprLiteral::Bool(true)));
    Ok(())
}

#[test]
fn parse_expr_double_negation_parses_correctly() -> TestCaseResult {
    let expr = parse("--5")?;
    let (op1, inner1) = as_unary(&expr)?;
    prop_assert_eq!(op1, UnaryOp::Neg);
    let (op2, inner2) = as_unary(inner1)?;
    prop_assert_eq!(op2, UnaryOp::Neg);
    prop_assert_eq!(inner2, &ExprAst::Literal(ExprLiteral::I64(5)));
    Ok(())
}

#[test]
fn parse_expr_rejects_trailing_operator() -> TestCaseResult {
    let result = parse("1 +");
    prop_assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "trailing operator should produce UnexpectedToken"
    );
    Ok(())
}

#[test]
fn parse_expr_rejects_double_operator() -> TestCaseResult {
    let result = parse("1 + * 2");
    prop_assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "double operator should produce UnexpectedToken"
    );
    Ok(())
}

#[test]
fn parse_expr_deeply_nested_parentheses_within_limit() -> TestCaseResult {
    let expr = parse("(((((((1 + 2)))))))")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Add);
    prop_assert_eq!(left, &ExprAst::Literal(ExprLiteral::I64(1)));
    prop_assert_eq!(right, &ExprAst::Literal(ExprLiteral::I64(2)));
    Ok(())
}

#[test]
fn parse_expr_rejects_empty_parentheses() -> TestCaseResult {
    let result = parse("()");
    prop_assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "empty parentheses should produce UnexpectedToken"
    );
    Ok(())
}

#[test]
fn parse_expr_rejects_extra_right_paren() -> TestCaseResult {
    let result = parse("1)");
    prop_assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "trailing right paren should produce UnexpectedToken"
    );
    Ok(())
}

#[test]
fn parse_expr_rejects_unknown_identifier_without_paren() -> TestCaseResult {
    let result = parse("foo");
    let Err(ExprError::UnexpectedToken { token }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected UnexpectedToken".into(),
        }
        .into());
    };
    prop_assert!(
        token.contains("unknown identifier"),
        "token should mention unknown identifier, got: {token}"
    );
    Ok(())
}

#[test]
fn parse_expr_null_equality_parses_as_binary_eq() -> TestCaseResult {
    let expr = parse("null == null")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Eq);
    prop_assert_eq!(left, &ExprAst::Literal(ExprLiteral::Null));
    prop_assert_eq!(right, &ExprAst::Literal(ExprLiteral::Null));
    Ok(())
}

#[test]
fn parse_expr_rejects_helper_with_too_many_args() -> TestCaseResult {
    let result = parse("contains(1, 2, 3, 4, 5, 6, 7, 8, 9)");
    prop_assert!(
        matches!(result, Err(ExprError::TooManyHelperArgs { len: 9, max: 8 })),
        "9 helper args should exceed the 8-arg limit"
    );
    Ok(())
}

#[test]
fn blackhat_pa_001_deep_nesting_no_crash() {
    let depth = usize::from(crate::parser::MAX_DEPTH).saturating_add(2);
    let open = "(".repeat(depth);
    let close = ")".repeat(depth);
    let source = format!("{open}true{close}");
    let result = parse(&source);
    assert!(
        matches!(result, Err(ExprError::ParseDepthExceeded { .. })),
        "BH-PA-001: deeply nested parens must hit depth limit"
    );
}

#[test]
fn blackhat_pa_002_unknown_identifier_rejected() -> TestCaseResult {
    let result = parse("foo");
    let Err(ExprError::UnexpectedToken { token }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected UnexpectedToken".into(),
        }
        .into());
    };
    prop_assert!(token.contains("unknown identifier"), "got: {token}");
    Ok(())
}

#[test]
fn blackhat_pa_003_helper_arity_mismatch() -> TestCaseResult {
    let result = parse("contains(1)");
    let Err(ExprError::HelperArityMismatch {
        helper,
        expected,
        actual,
    }) = result
    else {
        return Err(ExprError::UnexpectedToken {
            token: "expected HelperArityMismatch".into(),
        }
        .into());
    };
    prop_assert_eq!(helper, "contains");
    prop_assert_eq!(expected, 2);
    prop_assert_eq!(actual, 1);
    Ok(())
}

#[test]
fn blackhat_pa_004_trailing_operator() {
    let result = parse("1 +");
    assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "BH-PA-004: trailing operator should error"
    );
}

#[test]
fn blackhat_pa_005_empty_parens_rejected() {
    let result = parse("()");
    assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "BH-PA-005: empty parens should error"
    );
}

#[test]
fn blackhat_pa_006_double_operator_rejected() {
    let result = parse("1 + * 2");
    assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "BH-PA-006: double operator should error"
    );
}

#[test]
fn blackhat_pa_007_extra_rparen_rejected() {
    let result = parse("1)");
    assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "BH-PA-007: extra right paren should error"
    );
}

#[test]
fn blackhat_pa_008_missing_rparen_rejected() {
    let result = parse("(1 + 2");
    assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "BH-PA-008: missing right paren should error"
    );
}

#[test]
fn parse_expr_at_max_depth_succeeds() -> TestCaseResult {
    let depth = usize::from(crate::parser::MAX_DEPTH);
    let open = "(".repeat(depth);
    let close = ")".repeat(depth);
    let source = format!("{open}42{close}");
    let expr = parse(&source)?;
    prop_assert_eq!(expr, ExprAst::Literal(ExprLiteral::I64(42)));
    Ok(())
}

#[test]
fn parse_expr_one_past_max_depth_fails() {
    let depth = usize::from(crate::parser::MAX_DEPTH).saturating_add(1);
    let open = "(".repeat(depth);
    let close = ")".repeat(depth);
    let source = format!("{open}42{close}");
    let result = parse(&source);
    assert!(
        matches!(result, Err(ExprError::ParseDepthExceeded { .. })),
        "MAX_DEPTH + 1 must fail"
    );
}

#[test]
fn parse_expr_eight_args_on_two_arity_helper_is_arity_mismatch() -> TestCaseResult {
    let result = parse("contains(1, 2, 3, 4, 5, 6, 7, 8)");
    let Err(ExprError::HelperArityMismatch {
        helper,
        expected,
        actual,
    }) = result
    else {
        return Err(TestCaseError::fail("expected HelperArityMismatch"));
    };
    prop_assert_eq!(helper, "contains");
    prop_assert_eq!(expected, 2);
    prop_assert_eq!(actual, 8);
    Ok(())
}

#[test]
fn parse_expr_eight_args_on_unary_helper_is_arity_mismatch() -> TestCaseResult {
    let result = parse("exists(1, 2, 3, 4, 5, 6, 7, 8)");
    let Err(ExprError::HelperArityMismatch {
        helper,
        expected,
        actual,
    }) = result
    else {
        return Err(TestCaseError::fail("expected HelperArityMismatch"));
    };
    prop_assert_eq!(helper, "exists");
    prop_assert_eq!(expected, 1);
    prop_assert_eq!(actual, 8);
    Ok(())
}

#[test]
fn parse_expr_many_chained_negations() -> TestCaseResult {
    let expr = parse("-----42")?;
    let mut current = &expr;
    for _ in 0..5 {
        let (op, inner) = as_unary(current)?;
        prop_assert_eq!(op, UnaryOp::Neg);
        current = inner;
    }
    prop_assert_eq!(current, &ExprAst::Literal(ExprLiteral::I64(42)));
    Ok(())
}

#[test]
fn parse_expr_mixed_not_and_neg_chain() -> TestCaseResult {
    let expr = parse("not - not - true")?;
    let (op1, inner1) = as_unary(&expr)?;
    prop_assert_eq!(op1, UnaryOp::Not);
    let (op2, inner2) = as_unary(inner1)?;
    prop_assert_eq!(op2, UnaryOp::Neg);
    let (op3, inner3) = as_unary(inner2)?;
    prop_assert_eq!(op3, UnaryOp::Not);
    let (op4, inner4) = as_unary(inner3)?;
    prop_assert_eq!(op4, UnaryOp::Neg);
    prop_assert_eq!(inner4, &ExprAst::Literal(ExprLiteral::Bool(true)));
    Ok(())
}

#[test]
fn parse_expr_not_on_helper_call() -> TestCaseResult {
    let expr = parse("not exists($x)")?;
    let (op, inner) = as_unary(&expr)?;
    prop_assert_eq!(op, UnaryOp::Not);
    let (name, args) = as_helper(inner)?;
    prop_assert_eq!(name, ExprHelper::Exists);
    prop_assert_eq!(args.len(), 1);
    Ok(())
}

#[test]
fn parse_expr_neg_on_helper_call() -> TestCaseResult {
    let expr = parse("-length($items)")?;
    let (op, inner) = as_unary(&expr)?;
    prop_assert_eq!(op, UnaryOp::Neg);
    let (name, args) = as_helper(inner)?;
    prop_assert_eq!(name, ExprHelper::Length);
    prop_assert_eq!(args.len(), 1);
    Ok(())
}

#[test]
fn parse_expr_long_left_assoc_chain() -> TestCaseResult {
    let expr = parse("1 + 2 + 3 + 4 + 5")?;
    let (op1, left1, _right1) = as_binary(&expr)?;
    prop_assert_eq!(op1, BinaryOp::Add);
    let (op2, left2, _right2) = as_binary(left1)?;
    prop_assert_eq!(op2, BinaryOp::Add);
    let (op3, left3, _right3) = as_binary(left2)?;
    prop_assert_eq!(op3, BinaryOp::Add);
    let (op4, left4, _right4) = as_binary(left3)?;
    prop_assert_eq!(op4, BinaryOp::Add);
    prop_assert_eq!(left4, &ExprAst::Literal(ExprLiteral::I64(1)));
    Ok(())
}

#[test]
fn parse_expr_mixed_precedence_chain() -> TestCaseResult {
    let expr = parse("1 + 2 * 3 + 4 / 2")?;
    let (op1, left1, right1) = as_binary(&expr)?;
    prop_assert_eq!(op1, BinaryOp::Add);
    let (op2, left2, right2) = as_binary(left1)?;
    prop_assert_eq!(op2, BinaryOp::Add);
    prop_assert_eq!(left2, &ExprAst::Literal(ExprLiteral::I64(1)));
    let (mul_op, _, _) = as_binary(right2)?;
    prop_assert_eq!(mul_op, BinaryOp::Mul);
    let (div_op, _, _) = as_binary(right1)?;
    prop_assert_eq!(div_op, BinaryOp::Div);
    Ok(())
}

#[test]
fn parse_expr_all_comparisons_in_one_expr() -> TestCaseResult {
    let expr = parse("1 < 2 and 3 <= 4 and 5 > 4 and 6 >= 5 and 7 == 7 and 8 != 9")?;
    let (op1, left1, right1) = as_binary(&expr)?;
    prop_assert_eq!(op1, BinaryOp::And);
    let (op_b1, bl1, br1) = as_binary(right1)?;
    prop_assert_eq!(op_b1, BinaryOp::NotEq);
    prop_assert_eq!(bl1, &ExprAst::Literal(ExprLiteral::I64(8)));
    prop_assert_eq!(br1, &ExprAst::Literal(ExprLiteral::I64(9)));
    let (op2, left2, right2) = as_binary(left1)?;
    prop_assert_eq!(op2, BinaryOp::And);
    let (op_b2, bl2, br2) = as_binary(right2)?;
    prop_assert_eq!(op_b2, BinaryOp::Eq);
    prop_assert_eq!(bl2, &ExprAst::Literal(ExprLiteral::I64(7)));
    prop_assert_eq!(br2, &ExprAst::Literal(ExprLiteral::I64(7)));
    let (op3, left3, right3) = as_binary(left2)?;
    prop_assert_eq!(op3, BinaryOp::And);
    let (op_b3, bl3, br3) = as_binary(right3)?;
    prop_assert_eq!(op_b3, BinaryOp::Gte);
    prop_assert_eq!(bl3, &ExprAst::Literal(ExprLiteral::I64(6)));
    prop_assert_eq!(br3, &ExprAst::Literal(ExprLiteral::I64(5)));
    let (op4, left4, right4) = as_binary(left3)?;
    prop_assert_eq!(op4, BinaryOp::And);
    let (op_b4, bl4, br4) = as_binary(right4)?;
    prop_assert_eq!(op_b4, BinaryOp::Gt);
    prop_assert_eq!(bl4, &ExprAst::Literal(ExprLiteral::I64(5)));
    prop_assert_eq!(br4, &ExprAst::Literal(ExprLiteral::I64(4)));
    let (op5, left5, right5) = as_binary(left4)?;
    prop_assert_eq!(op5, BinaryOp::And);
    let (op_b5, bl5, br5) = as_binary(right5)?;
    prop_assert_eq!(op_b5, BinaryOp::Lte);
    prop_assert_eq!(bl5, &ExprAst::Literal(ExprLiteral::I64(3)));
    prop_assert_eq!(br5, &ExprAst::Literal(ExprLiteral::I64(4)));
    let (op_last, ll, lr) = as_binary(left5)?;
    prop_assert_eq!(op_last, BinaryOp::Lt);
    prop_assert_eq!(ll, &ExprAst::Literal(ExprLiteral::I64(1)));
    prop_assert_eq!(lr, &ExprAst::Literal(ExprLiteral::I64(2)));
    Ok(())
}

#[test]
fn parse_expr_a_and_b_or_c_and_d() -> TestCaseResult {
    let expr = parse("true and false or false and true")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Or);
    let (lop, _, _) = as_binary(left)?;
    prop_assert_eq!(lop, BinaryOp::And);
    let (rop, _, _) = as_binary(right)?;
    prop_assert_eq!(rop, BinaryOp::And);
    Ok(())
}

#[test]
fn parse_expr_helper_in_binary_expression() -> TestCaseResult {
    let expr = parse("length($x) > 0 and empty($y) == false")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::And);
    let (lop, _, _) = as_binary(left)?;
    prop_assert_eq!(lop, BinaryOp::Gt);
    let (rop, _, _) = as_binary(right)?;
    prop_assert_eq!(rop, BinaryOp::Eq);
    Ok(())
}

#[test]
fn parse_expr_parens_inside_helper_args() -> TestCaseResult {
    let expr = parse("contains((1 + 2), (3 * 4))")?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::Contains);
    prop_assert_eq!(args.len(), 2);
    Ok(())
}

#[test]
fn parse_expr_string_eq_string() -> TestCaseResult {
    let expr = parse("\"abc\" == \"abc\"")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Eq);
    prop_assert_eq!(left, &ExprAst::Literal(ExprLiteral::Text(Box::from("abc"))));
    prop_assert_eq!(
        right,
        &ExprAst::Literal(ExprLiteral::Text(Box::from("abc")))
    );
    Ok(())
}

#[test]
fn parse_expr_float_with_all_arith_ops() -> TestCaseResult {
    let expr = parse("1.5 + 2.5 * 3.0 / 1.0 - 0.5")?;
    let (op1, left1, _right1) = as_binary(&expr)?;
    prop_assert_eq!(op1, BinaryOp::Sub);
    let (op2, _left2, _right2) = as_binary(left1)?;
    prop_assert_eq!(op2, BinaryOp::Add);
    Ok(())
}

#[test]
fn parse_expr_null_in_comparison() -> TestCaseResult {
    let expr = parse("null != true")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::NotEq);
    prop_assert_eq!(left, &ExprAst::Literal(ExprLiteral::Null));
    prop_assert_eq!(right, &ExprAst::Literal(ExprLiteral::Bool(true)));
    Ok(())
}

#[test]
fn parse_expr_neg_on_reference() -> TestCaseResult {
    let expr = parse("-$value")?;
    let (op, inner) = as_unary(&expr)?;
    prop_assert_eq!(op, UnaryOp::Neg);
    prop_assert_eq!(inner, &ExprAst::Reference(Box::from("$value")));
    Ok(())
}

#[test]
fn parse_expr_deeply_nested_in_helper_args() -> TestCaseResult {
    let depth = usize::from(crate::parser::MAX_DEPTH).saturating_sub(2);
    let open = "(".repeat(depth);
    let close = ")".repeat(depth);
    let source = format!("contains({open}1{close}, 2)");
    let expr = parse(&source)?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::Contains);
    prop_assert_eq!(args.len(), 2);
    Ok(())
}

#[test]
fn parse_expr_max_i64() -> TestCaseResult {
    let expr = parse("9223372036854775807")?;
    prop_assert_eq!(
        expr,
        ExprAst::Literal(ExprLiteral::I64(9223372036854775807))
    );
    Ok(())
}

#[test]
fn parse_expr_neg_max_i64() -> TestCaseResult {
    let expr = parse("-9223372036854775807")?;
    let (op, inner) = as_unary(&expr)?;
    prop_assert_eq!(op, UnaryOp::Neg);
    prop_assert_eq!(
        inner,
        &ExprAst::Literal(ExprLiteral::I64(9223372036854775807))
    );
    Ok(())
}

#[test]
fn parse_expr_many_unary_ops_within_depth() -> TestCaseResult {
    let depth = usize::from(crate::parser::MAX_DEPTH);
    let source = format!("{}true", "not ".repeat(depth));
    let expr = parse(&source)?;
    let mut current = &expr;
    for _ in 0..depth {
        let (op, inner) = as_unary(current)?;
        prop_assert_eq!(op, UnaryOp::Not);
        current = inner;
    }
    prop_assert_eq!(current, &ExprAst::Literal(ExprLiteral::Bool(true)));
    Ok(())
}

#[test]
fn parse_expr_rejects_unclosed_paren_with_content() {
    let result = parse("(1 + 2 * 3");
    assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "unclosed paren with content should error"
    );
}

#[test]
fn parse_expr_rejects_extra_open_paren() {
    let result = parse("((1)");
    assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "mismatched parens should error"
    );
}

#[test]
fn parse_expr_rejects_bare_comma() {
    let result = parse("1 , 2");
    assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "bare comma in expression should error"
    );
}

#[test]
fn parse_expr_rejects_extra_tokens_after_valid_expr() {
    let result = parse("1 + 2 3");
    assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "extra tokens after valid expr should error"
    );
}

#[test]
fn parse_expr_unary_nesting_exceeding_max_depth() {
    let depth = usize::from(crate::parser::MAX_DEPTH).saturating_add(2);
    let source = format!("{}true", "not ".repeat(depth));
    let result = parse(&source);
    assert!(
        matches!(result, Err(ExprError::ParseDepthExceeded { .. })),
        "excessive unary nesting must hit depth limit"
    );
}

#[test]
fn blackhat_pa_009_too_many_helper_args_at_boundary() {
    let result = parse("contains(1, 2, 3, 4, 5, 6, 7, 8, 9)");
    assert!(
        matches!(result, Err(ExprError::TooManyHelperArgs { len: 9, max: 8 })),
        "BH-PA-009: 9 args should hit TooManyHelperArgs"
    );
}

#[test]
fn blackhat_pa_010_unknown_helper_in_binary_expr() {
    let result = parse("bad_func(1) and true");
    assert!(
        matches!(result, Err(ExprError::UnknownHelper { .. })),
        "BH-PA-010: unknown helper should be rejected"
    );
}

#[test]
fn blackhat_pa_011_deep_binary_chain_no_overflow() -> TestCaseResult {
    let depth = usize::from(crate::parser::MAX_DEPTH);
    let parts: Vec<String> = (0..=depth).map(|i| i.to_string()).collect();
    let source = parts.join(" + ");
    let expr = parse(&source)?;
    let (op, _, _) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Add);
    Ok(())
}

#[test]
fn blackhat_pa_012_empty_string_literal() -> TestCaseResult {
    let expr = parse("\"\"")?;
    prop_assert_eq!(expr, ExprAst::Literal(ExprLiteral::Text(Box::from(""))));
    Ok(())
}

#[test]
fn blackhat_pa_013_helper_with_deep_arg_expr() -> TestCaseResult {
    let depth = usize::from(crate::parser::MAX_DEPTH).saturating_sub(3);
    let open = "(".repeat(depth);
    let close = ")".repeat(depth);
    let source = format!("exists({open}1 + 2{close})");
    let expr = parse(&source)?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::Exists);
    prop_assert_eq!(args.len(), 1);
    Ok(())
}

#[test]
fn blackhat_pa_014_multi_digit_integers() -> TestCaseResult {
    let expr = parse("100 + 9999")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Add);
    prop_assert_eq!(left, &ExprAst::Literal(ExprLiteral::I64(100)));
    prop_assert_eq!(right, &ExprAst::Literal(ExprLiteral::I64(9999)));
    Ok(())
}

#[test]
fn blackhat_pa_015_negation_of_zero() -> TestCaseResult {
    let expr = parse("-0")?;
    let (op, inner) = as_unary(&expr)?;
    prop_assert_eq!(op, UnaryOp::Neg);
    prop_assert_eq!(inner, &ExprAst::Literal(ExprLiteral::I64(0)));
    Ok(())
}
