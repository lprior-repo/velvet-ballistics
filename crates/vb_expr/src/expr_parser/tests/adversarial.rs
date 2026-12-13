#![forbid(unsafe_code)]
#![allow(dead_code, unused_imports)]

use crate::ExprError;
use crate::lexer::{BinaryOp, UnaryOp};
use crate::parser::{ExprAst, ExprHelper, ExprLiteral};

use super::{as_binary, as_helper, as_unary, parse};

#[test]
fn parse_expr_chained_unary_not_true() -> crate::ExprResult<()> {
    let expr = parse("not not not not true")?;
    let (op1, inner1) = as_unary(&expr)?;
    assert_eq!(op1, UnaryOp::Not);
    let (op2, inner2) = as_unary(inner1)?;
    assert_eq!(op2, UnaryOp::Not);
    let (op3, inner3) = as_unary(inner2)?;
    assert_eq!(op3, UnaryOp::Not);
    let (op4, inner4) = as_unary(inner3)?;
    assert_eq!(op4, UnaryOp::Not);
    assert_eq!(*inner4, ExprAst::Literal(ExprLiteral::Bool(true)));
    Ok(())
}

#[test]
fn parse_expr_double_negation_parses_correctly() -> crate::ExprResult<()> {
    let expr = parse("--5")?;
    let (op1, inner1) = as_unary(&expr)?;
    assert_eq!(op1, UnaryOp::Neg);
    let (op2, inner2) = as_unary(inner1)?;
    assert_eq!(op2, UnaryOp::Neg);
    assert_eq!(*inner2, ExprAst::Literal(ExprLiteral::I64(5)));
    Ok(())
}

#[test]
fn parse_expr_rejects_trailing_operator() -> crate::ExprResult<()> {
    let result = parse("1 +");
    assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "trailing operator should produce UnexpectedToken"
    );
    Ok(())
}

#[test]
fn parse_expr_rejects_double_operator() -> crate::ExprResult<()> {
    let result = parse("1 + * 2");
    assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "double operator should produce UnexpectedToken"
    );
    Ok(())
}

#[test]
fn parse_expr_deeply_nested_parentheses_within_limit() -> crate::ExprResult<()> {
    let expr = parse("(((((((1 + 2)))))))")?;
    let (op, left, right) = as_binary(&expr)?;
    assert_eq!(op, BinaryOp::Add);
    assert_eq!(*left, ExprAst::Literal(ExprLiteral::I64(1)));
    assert_eq!(*right, ExprAst::Literal(ExprLiteral::I64(2)));
    Ok(())
}

#[test]
fn parse_expr_rejects_empty_parentheses() -> crate::ExprResult<()> {
    let result = parse("()");
    assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "empty parentheses should produce UnexpectedToken"
    );
    Ok(())
}

#[test]
fn parse_expr_rejects_extra_right_paren() -> crate::ExprResult<()> {
    let result = parse("1)");
    assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "trailing right paren should produce UnexpectedToken"
    );
    Ok(())
}

#[test]
fn parse_expr_rejects_unknown_identifier_without_paren() -> crate::ExprResult<()> {
    let result = parse("foo");
    let Err(ExprError::UnexpectedToken { token }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected UnexpectedToken".into(),
        });
    };
    assert!(
        token.contains("unknown identifier"),
        "token should mention unknown identifier, got: {token}"
    );
    Ok(())
}

#[test]
fn parse_expr_null_equality_parses_as_binary_eq() -> crate::ExprResult<()> {
    let expr = parse("null == null")?;
    let (op, left, right) = as_binary(&expr)?;
    assert_eq!(op, BinaryOp::Eq);
    assert_eq!(*left, ExprAst::Literal(ExprLiteral::Null));
    assert_eq!(*right, ExprAst::Literal(ExprLiteral::Null));
    Ok(())
}

#[test]
fn parse_expr_rejects_helper_with_too_many_args() -> crate::ExprResult<()> {
    let result = parse("contains(1, 2, 3, 4, 5, 6, 7, 8, 9)");
    assert!(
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
fn blackhat_pa_002_unknown_identifier_rejected() -> crate::ExprResult<()> {
    let result = parse("foo");
    let Err(ExprError::UnexpectedToken { token }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected UnexpectedToken".into(),
        });
    };
    assert!(token.contains("unknown identifier"), "got: {token}");
    Ok(())
}

#[test]
fn blackhat_pa_003_helper_arity_mismatch() -> crate::ExprResult<()> {
    let result = parse("contains(1)");
    let Err(ExprError::HelperArityMismatch {
        helper,
        expected,
        actual,
    }) = result
    else {
        return Err(ExprError::UnexpectedToken {
            token: "expected HelperArityMismatch".into(),
        });
    };
    assert_eq!(helper, "contains");
    assert_eq!(expected, 2);
    assert_eq!(actual, 1);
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
fn parse_expr_at_max_depth_succeeds() -> crate::ExprResult<()> {
    let depth = usize::from(crate::parser::MAX_DEPTH);
    let open = "(".repeat(depth);
    let close = ")".repeat(depth);
    let source = format!("{open}42{close}");
    let expr = parse(&source)?;
    assert_eq!(expr, ExprAst::Literal(ExprLiteral::I64(42)));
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
fn parse_expr_eight_args_on_two_arity_helper_is_arity_mismatch() -> crate::ExprResult<()> {
    let result = parse("contains(1, 2, 3, 4, 5, 6, 7, 8)");
    let Err(ExprError::HelperArityMismatch {
        helper,
        expected,
        actual,
    }) = result
    else {
        panic!("expected HelperArityMismatch");
    };
    assert_eq!(helper, "contains");
    assert_eq!(expected, 2);
    assert_eq!(actual, 8);
    Ok(())
}

#[test]
fn parse_expr_eight_args_on_unary_helper_is_arity_mismatch() -> crate::ExprResult<()> {
    let result = parse("exists(1, 2, 3, 4, 5, 6, 7, 8)");
    let Err(ExprError::HelperArityMismatch {
        helper,
        expected,
        actual,
    }) = result
    else {
        panic!("expected HelperArityMismatch");
    };
    assert_eq!(helper, "exists");
    assert_eq!(expected, 1);
    assert_eq!(actual, 8);
    Ok(())
}

#[test]
fn parse_expr_many_chained_negations() -> crate::ExprResult<()> {
    let expr = parse("-----42")?;
    let mut current = &expr;
    for _ in 0..5 {
        let (op, inner) = as_unary(current)?;
        assert_eq!(op, UnaryOp::Neg);
        current = inner;
    }
    assert_eq!(*current, ExprAst::Literal(ExprLiteral::I64(42)));
    Ok(())
}

#[test]
fn parse_expr_mixed_not_and_neg_chain() -> crate::ExprResult<()> {
    let expr = parse("not - not - true")?;
    let (op1, inner1) = as_unary(&expr)?;
    assert_eq!(op1, UnaryOp::Not);
    let (op2, inner2) = as_unary(inner1)?;
    assert_eq!(op2, UnaryOp::Neg);
    let (op3, inner3) = as_unary(inner2)?;
    assert_eq!(op3, UnaryOp::Not);
    let (op4, inner4) = as_unary(inner3)?;
    assert_eq!(op4, UnaryOp::Neg);
    assert_eq!(*inner4, ExprAst::Literal(ExprLiteral::Bool(true)));
    Ok(())
}

#[test]
fn parse_expr_not_on_helper_call() -> crate::ExprResult<()> {
    let expr = parse("not exists($x)")?;
    let (op, inner) = as_unary(&expr)?;
    assert_eq!(op, UnaryOp::Not);
    let (name, args) = as_helper(inner)?;
    assert_eq!(name, ExprHelper::Exists);
    assert_eq!(args.len(), 1);
    Ok(())
}

#[test]
fn parse_expr_neg_on_helper_call() -> crate::ExprResult<()> {
    let expr = parse("-length($items)")?;
    let (op, inner) = as_unary(&expr)?;
    assert_eq!(op, UnaryOp::Neg);
    let (name, args) = as_helper(inner)?;
    assert_eq!(name, ExprHelper::Length);
    assert_eq!(args.len(), 1);
    Ok(())
}

#[test]
fn parse_expr_long_left_assoc_chain() -> crate::ExprResult<()> {
    let expr = parse("1 + 2 + 3 + 4 + 5")?;
    let (op1, left1, _right1) = as_binary(&expr)?;
    assert_eq!(op1, BinaryOp::Add);
    let (op2, left2, _right2) = as_binary(left1)?;
    assert_eq!(op2, BinaryOp::Add);
    let (op3, left3, _right3) = as_binary(left2)?;
    assert_eq!(op3, BinaryOp::Add);
    let (op4, left4, _right4) = as_binary(left3)?;
    assert_eq!(op4, BinaryOp::Add);
    assert_eq!(*left4, ExprAst::Literal(ExprLiteral::I64(1)));
    Ok(())
}

#[test]
fn parse_expr_mixed_precedence_chain() -> crate::ExprResult<()> {
    let expr = parse("1 + 2 * 3 + 4 / 2")?;
    let (op1, left1, right1) = as_binary(&expr)?;
    assert_eq!(op1, BinaryOp::Add);
    let (op2, left2, right2) = as_binary(left1)?;
    assert_eq!(op2, BinaryOp::Add);
    assert_eq!(*left2, ExprAst::Literal(ExprLiteral::I64(1)));
    let (mul_op, _, _) = as_binary(right2)?;
    assert_eq!(mul_op, BinaryOp::Mul);
    let (div_op, _, _) = as_binary(right1)?;
    assert_eq!(div_op, BinaryOp::Div);
    Ok(())
}

#[test]
fn parse_expr_all_comparisons_in_one_expr() -> crate::ExprResult<()> {
    let expr = parse("1 < 2 and 3 <= 4 and 5 > 4 and 6 >= 5 and 7 == 7 and 8 != 9")?;
    let (op1, left1, right1) = as_binary(&expr)?;
    assert_eq!(op1, BinaryOp::And);
    let (op_b1, bl1, br1) = as_binary(right1)?;
    assert_eq!(op_b1, BinaryOp::NotEq);
    assert_eq!(*bl1, ExprAst::Literal(ExprLiteral::I64(8)));
    assert_eq!(*br1, ExprAst::Literal(ExprLiteral::I64(9)));
    let (op2, left2, right2) = as_binary(left1)?;
    assert_eq!(op2, BinaryOp::And);
    let (op_b2, bl2, br2) = as_binary(right2)?;
    assert_eq!(op_b2, BinaryOp::Eq);
    assert_eq!(*bl2, ExprAst::Literal(ExprLiteral::I64(7)));
    assert_eq!(*br2, ExprAst::Literal(ExprLiteral::I64(7)));
    let (op3, left3, right3) = as_binary(left2)?;
    assert_eq!(op3, BinaryOp::And);
    let (op_b3, bl3, br3) = as_binary(right3)?;
    assert_eq!(op_b3, BinaryOp::Gte);
    assert_eq!(*bl3, ExprAst::Literal(ExprLiteral::I64(6)));
    assert_eq!(*br3, ExprAst::Literal(ExprLiteral::I64(5)));
    let (op4, left4, right4) = as_binary(left3)?;
    assert_eq!(op4, BinaryOp::And);
    let (op_b4, bl4, br4) = as_binary(right4)?;
    assert_eq!(op_b4, BinaryOp::Gt);
    assert_eq!(*bl4, ExprAst::Literal(ExprLiteral::I64(5)));
    assert_eq!(*br4, ExprAst::Literal(ExprLiteral::I64(4)));
    let (op5, left5, right5) = as_binary(left4)?;
    assert_eq!(op5, BinaryOp::And);
    let (op_b5, bl5, br5) = as_binary(right5)?;
    assert_eq!(op_b5, BinaryOp::Lte);
    assert_eq!(*bl5, ExprAst::Literal(ExprLiteral::I64(3)));
    assert_eq!(*br5, ExprAst::Literal(ExprLiteral::I64(4)));
    let (op_last, ll, lr) = as_binary(left5)?;
    assert_eq!(op_last, BinaryOp::Lt);
    assert_eq!(*ll, ExprAst::Literal(ExprLiteral::I64(1)));
    assert_eq!(*lr, ExprAst::Literal(ExprLiteral::I64(2)));
    Ok(())
}

#[test]
fn parse_expr_a_and_b_or_c_and_d() -> crate::ExprResult<()> {
    let expr = parse("true and false or false and true")?;
    let (op, left, right) = as_binary(&expr)?;
    assert_eq!(op, BinaryOp::Or);
    let (lop, _, _) = as_binary(left)?;
    assert_eq!(lop, BinaryOp::And);
    let (rop, _, _) = as_binary(right)?;
    assert_eq!(rop, BinaryOp::And);
    Ok(())
}

#[test]
fn parse_expr_helper_in_binary_expression() -> crate::ExprResult<()> {
    let expr = parse("length($x) > 0 and empty($y) == false")?;
    let (op, left, right) = as_binary(&expr)?;
    assert_eq!(op, BinaryOp::And);
    let (lop, _, _) = as_binary(left)?;
    assert_eq!(lop, BinaryOp::Gt);
    let (rop, _, _) = as_binary(right)?;
    assert_eq!(rop, BinaryOp::Eq);
    Ok(())
}

#[test]
fn parse_expr_parens_inside_helper_args() -> crate::ExprResult<()> {
    let expr = parse("contains((1 + 2), (3 * 4))")?;
    let (name, args) = as_helper(&expr)?;
    assert_eq!(name, ExprHelper::Contains);
    assert_eq!(args.len(), 2);
    Ok(())
}

#[test]
fn parse_expr_string_eq_string() -> crate::ExprResult<()> {
    let expr = parse("\"abc\" == \"abc\"")?;
    let (op, left, right) = as_binary(&expr)?;
    assert_eq!(op, BinaryOp::Eq);
    assert_eq!(*left, ExprAst::Literal(ExprLiteral::Text(Box::from("abc"))));
    assert_eq!(
        *right,
        ExprAst::Literal(ExprLiteral::Text(Box::from("abc")))
    );
    Ok(())
}

#[test]
fn parse_expr_float_with_all_arith_ops() -> crate::ExprResult<()> {
    let expr = parse("1.5 + 2.5 * 3.0 / 1.0 - 0.5")?;
    let (op1, left1, _right1) = as_binary(&expr)?;
    assert_eq!(op1, BinaryOp::Sub);
    let (op2, _left2, _right2) = as_binary(left1)?;
    assert_eq!(op2, BinaryOp::Add);
    Ok(())
}

#[test]
fn parse_expr_null_in_comparison() -> crate::ExprResult<()> {
    let expr = parse("null != true")?;
    let (op, left, right) = as_binary(&expr)?;
    assert_eq!(op, BinaryOp::NotEq);
    assert_eq!(*left, ExprAst::Literal(ExprLiteral::Null));
    assert_eq!(*right, ExprAst::Literal(ExprLiteral::Bool(true)));
    Ok(())
}

#[test]
fn parse_expr_neg_on_reference() -> crate::ExprResult<()> {
    let expr = parse("-$value")?;
    let (op, inner) = as_unary(&expr)?;
    assert_eq!(op, UnaryOp::Neg);
    assert_eq!(*inner, ExprAst::Reference(Box::from("$value")));
    Ok(())
}

#[test]
fn parse_expr_deeply_nested_in_helper_args() -> crate::ExprResult<()> {
    let depth = usize::from(crate::parser::MAX_DEPTH).saturating_sub(2);
    let open = "(".repeat(depth);
    let close = ")".repeat(depth);
    let source = format!("contains({open}1{close}, 2)");
    let expr = parse(&source)?;
    let (name, args) = as_helper(&expr)?;
    assert_eq!(name, ExprHelper::Contains);
    assert_eq!(args.len(), 2);
    Ok(())
}

#[test]
fn parse_expr_max_i64() -> crate::ExprResult<()> {
    let expr = parse("9223372036854775807")?;
    assert_eq!(
        expr,
        ExprAst::Literal(ExprLiteral::I64(9223372036854775807))
    );
    Ok(())
}

#[test]
fn parse_expr_neg_max_i64() -> crate::ExprResult<()> {
    let expr = parse("-9223372036854775807")?;
    let (op, inner) = as_unary(&expr)?;
    assert_eq!(op, UnaryOp::Neg);
    assert_eq!(
        *inner,
        ExprAst::Literal(ExprLiteral::I64(9223372036854775807))
    );
    Ok(())
}

#[test]
fn parse_expr_many_unary_ops_within_depth() -> crate::ExprResult<()> {
    let depth = usize::from(crate::parser::MAX_DEPTH);
    let source = format!("{}true", "not ".repeat(depth));
    let expr = parse(&source)?;
    let mut current = &expr;
    for _ in 0..depth {
        let (op, inner) = as_unary(current)?;
        assert_eq!(op, UnaryOp::Not);
        current = inner;
    }
    assert_eq!(*current, ExprAst::Literal(ExprLiteral::Bool(true)));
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
fn blackhat_pa_011_deep_binary_chain_no_overflow() -> crate::ExprResult<()> {
    let depth = usize::from(crate::parser::MAX_DEPTH);
    let parts: Vec<String> = (0..=depth).map(|i| i.to_string()).collect();
    let source = parts.join(" + ");
    let expr = parse(&source)?;
    let (op, _, _) = as_binary(&expr)?;
    assert_eq!(op, BinaryOp::Add);
    Ok(())
}

#[test]
fn blackhat_pa_012_empty_string_literal() -> crate::ExprResult<()> {
    let expr = parse("\"\"")?;
    assert_eq!(expr, ExprAst::Literal(ExprLiteral::Text(Box::from(""))));
    Ok(())
}

#[test]
fn blackhat_pa_013_helper_with_deep_arg_expr() -> crate::ExprResult<()> {
    let depth = usize::from(crate::parser::MAX_DEPTH).saturating_sub(3);
    let open = "(".repeat(depth);
    let close = ")".repeat(depth);
    let source = format!("exists({open}1 + 2{close})");
    let expr = parse(&source)?;
    let (name, args) = as_helper(&expr)?;
    assert_eq!(name, ExprHelper::Exists);
    assert_eq!(args.len(), 1);
    Ok(())
}

#[test]
fn blackhat_pa_014_multi_digit_integers() -> crate::ExprResult<()> {
    let expr = parse("100 + 9999")?;
    let (op, left, right) = as_binary(&expr)?;
    assert_eq!(op, BinaryOp::Add);
    assert_eq!(*left, ExprAst::Literal(ExprLiteral::I64(100)));
    assert_eq!(*right, ExprAst::Literal(ExprLiteral::I64(9999)));
    Ok(())
}

#[test]
fn blackhat_pa_015_negation_of_zero() -> crate::ExprResult<()> {
    let expr = parse("-0")?;
    let (op, inner) = as_unary(&expr)?;
    assert_eq!(op, UnaryOp::Neg);
    assert_eq!(*inner, ExprAst::Literal(ExprLiteral::I64(0)));
    Ok(())
}
