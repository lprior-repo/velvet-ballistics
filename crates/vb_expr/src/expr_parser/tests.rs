#![forbid(unsafe_code)]

#[allow(unused_imports)]
use crate::ExprError;
use crate::lexer::{BinaryOp, UnaryOp, lex_expr};
#[allow(unused_imports)]
use crate::parser::{ExprAst, ExprHelper, ExprLiteral, parse_expr};
use proptest::prop_assert;
use proptest::prop_assert_eq;
use proptest::test_runner::TestCaseError;
use proptest::test_runner::TestCaseResult;

mod adversarial;

#[allow(dead_code)]
fn parse(source: &str) -> crate::ExprResult<ExprAst> {
    let tokens = lex_expr(source)?;
    parse_expr(&tokens)
}

#[test]
fn parses_addition_with_multiplication_precedence() -> TestCaseResult {
    let expr = parse("1 + 2 * 3")?;
    let (op, _, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Add);
    let (right_op, _, _) = as_binary(right)?;
    prop_assert_eq!(right_op, BinaryOp::Mul);
    Ok(())
}

#[test]
fn parses_left_associative_subtraction() -> TestCaseResult {
    let expr = parse("1 - 2 - 3")?;
    let (op, left, _) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Sub);
    let (left_op, _, _) = as_binary(left)?;
    prop_assert_eq!(left_op, BinaryOp::Sub);
    Ok(())
}

#[test]
fn parses_not_and_or_precedence() -> TestCaseResult {
    let expr = parse("not $a and $b or $c")?;
    let (op, left, _) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Or);
    let (left_op, not_expr, _) = as_binary(left)?;
    prop_assert_eq!(left_op, BinaryOp::And);
    let (not_op, _) = as_unary(not_expr)?;
    prop_assert_eq!(not_op, UnaryOp::Not);
    Ok(())
}

#[test]
fn parses_helper_call() -> TestCaseResult {
    let expr = parse("contains($tags, \"urgent\")")?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::Contains);
    prop_assert_eq!(args.len(), 2);
    Ok(())
}

#[test]
fn rejects_unknown_helper() {
    let result = parse("unknown_func(1)");
    assert!(matches!(result, Err(ExprError::UnknownHelper { .. })));
}

#[test]
fn rejects_wrong_arity() {
    let result = parse("contains(1)");
    assert!(matches!(result, Err(ExprError::HelperArityMismatch { .. })));
}

#[test]
fn rejects_parse_depth() {
    let open = "(".repeat(usize::from(crate::parser::MAX_DEPTH).saturating_add(2));
    let close = ")".repeat(usize::from(crate::parser::MAX_DEPTH).saturating_add(2));
    let source = format!("{open}true{close}");
    let result = parse(&source);
    assert!(matches!(result, Err(ExprError::ParseDepthExceeded { .. })));
}

#[test]
fn parse_expr_parses_simple_addition() -> TestCaseResult {
    let expr = parse("5 + 3")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Add);
    prop_assert_eq!(left, &ExprAst::Literal(ExprLiteral::I64(5)));
    prop_assert_eq!(right, &ExprAst::Literal(ExprLiteral::I64(3)));
    Ok(())
}

#[test]
fn parse_expr_parses_operator_precedence_correctly() -> TestCaseResult {
    let expr = parse("1 + 2 * 3")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Add);
    prop_assert_eq!(left, &ExprAst::Literal(ExprLiteral::I64(1)));
    let (inner_op, _, _) = as_binary(right)?;
    prop_assert_eq!(inner_op, BinaryOp::Mul);
    Ok(())
}

#[test]
fn parse_expr_parses_parenthesized_grouping() -> TestCaseResult {
    let expr = parse("(1 + 2) * 3")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Mul);
    prop_assert_eq!(right, &ExprAst::Literal(ExprLiteral::I64(3)));
    let (inner_op, _, _) = as_binary(left)?;
    prop_assert_eq!(inner_op, BinaryOp::Add);
    Ok(())
}

#[test]
fn parse_expr_parses_unary_negation() -> TestCaseResult {
    let expr = parse("-5")?;
    let (op, inner) = as_unary(&expr)?;
    prop_assert_eq!(op, UnaryOp::Neg);
    prop_assert_eq!(inner, &ExprAst::Literal(ExprLiteral::I64(5)));
    Ok(())
}

#[test]
fn parse_expr_parses_boolean_not() -> TestCaseResult {
    let expr = parse("not true")?;
    let (op, inner) = as_unary(&expr)?;
    prop_assert_eq!(op, UnaryOp::Not);
    prop_assert_eq!(inner, &ExprAst::Literal(ExprLiteral::Bool(true)));
    Ok(())
}

#[test]
fn parse_expr_parses_comparison_operators() -> TestCaseResult {
    let expr = parse("5 == 5")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Eq);
    prop_assert_eq!(left, &ExprAst::Literal(ExprLiteral::I64(5)));
    prop_assert_eq!(right, &ExprAst::Literal(ExprLiteral::I64(5)));

    let expr_ne = parse("5 != 3")?;
    let (op_ne, _, _) = as_binary(&expr_ne)?;
    prop_assert_eq!(op_ne, BinaryOp::NotEq);

    let expr_lt = parse("1 < 2")?;
    let (op_lt, _, _) = as_binary(&expr_lt)?;
    prop_assert_eq!(op_lt, BinaryOp::Lt);

    let expr_gt = parse("2 > 1")?;
    let (op_gt, _, _) = as_binary(&expr_gt)?;
    prop_assert_eq!(op_gt, BinaryOp::Gt);

    let expr_lte = parse("1 <= 2")?;
    let (op_lte, _, _) = as_binary(&expr_lte)?;
    prop_assert_eq!(op_lte, BinaryOp::Lte);

    let expr_gte = parse("2 >= 1")?;
    let (op_gte, _, _) = as_binary(&expr_gte)?;
    prop_assert_eq!(op_gte, BinaryOp::Gte);
    Ok(())
}

#[test]
fn parse_expr_parses_logical_and_or() -> TestCaseResult {
    let expr = parse("true and false or true")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Or);
    prop_assert_eq!(right, &ExprAst::Literal(ExprLiteral::Bool(true)));
    let (left_op, _, _) = as_binary(left)?;
    prop_assert_eq!(left_op, BinaryOp::And);
    Ok(())
}

#[test]
fn parse_expr_parses_helper_call_with_arguments() -> TestCaseResult {
    let expr = parse("contains($x, $y)")?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::Contains);
    prop_assert_eq!(args.len(), 2);
    prop_assert_eq!(args.first(), Some(&ExprAst::Reference(Box::from("$x"))));
    prop_assert_eq!(args.get(1), Some(&ExprAst::Reference(Box::from("$y"))));
    Ok(())
}

#[test]
fn parse_expr_parses_variable_reference() -> TestCaseResult {
    let expr = parse("$data.field")?;
    prop_assert_eq!(expr, ExprAst::Reference(Box::from("$data.field")));
    Ok(())
}

#[test]
fn parse_expr_parses_null_literal() -> TestCaseResult {
    let expr = parse("null")?;
    prop_assert_eq!(expr, ExprAst::Literal(ExprLiteral::Null));
    Ok(())
}

#[test]
fn parse_expr_parses_boolean_literal_true_and_false() -> TestCaseResult {
    prop_assert_eq!(parse("true")?, ExprAst::Literal(ExprLiteral::Bool(true)));
    prop_assert_eq!(parse("false")?, ExprAst::Literal(ExprLiteral::Bool(false)));
    Ok(())
}

#[test]
fn parse_expr_parses_integer_literals() -> TestCaseResult {
    prop_assert_eq!(parse("0")?, ExprAst::Literal(ExprLiteral::I64(0)));
    prop_assert_eq!(parse("42")?, ExprAst::Literal(ExprLiteral::I64(42)));
    let neg_expr = parse("-7")?;
    let (op, inner) = as_unary(&neg_expr)?;
    prop_assert_eq!(op, UnaryOp::Neg);
    prop_assert_eq!(inner, &ExprAst::Literal(ExprLiteral::I64(7)));
    Ok(())
}

#[test]
fn parse_expr_parses_text_literal() -> TestCaseResult {
    let expr = parse("\"hello world\"")?;
    prop_assert_eq!(
        expr,
        ExprAst::Literal(ExprLiteral::Text(Box::from("hello world")))
    );
    Ok(())
}

#[test]
fn parse_expr_parses_text_literal_empty_string() -> TestCaseResult {
    let expr = parse("\"\"")?;
    prop_assert_eq!(expr, ExprAst::Literal(ExprLiteral::Text(Box::from(""))));
    Ok(())
}

#[test]
fn parse_expr_parses_subtraction() -> TestCaseResult {
    let expr = parse("10 - 4")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Sub);
    prop_assert_eq!(left, &ExprAst::Literal(ExprLiteral::I64(10)));
    prop_assert_eq!(right, &ExprAst::Literal(ExprLiteral::I64(4)));
    Ok(())
}

#[test]
fn parse_expr_parses_multiplication() -> TestCaseResult {
    let expr = parse("6 * 7")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Mul);
    prop_assert_eq!(left, &ExprAst::Literal(ExprLiteral::I64(6)));
    prop_assert_eq!(right, &ExprAst::Literal(ExprLiteral::I64(7)));
    Ok(())
}

#[test]
fn parse_expr_parses_division() -> TestCaseResult {
    let expr = parse("8 / 2")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Div);
    prop_assert_eq!(left, &ExprAst::Literal(ExprLiteral::I64(8)));
    prop_assert_eq!(right, &ExprAst::Literal(ExprLiteral::I64(2)));
    Ok(())
}

#[test]
fn parse_expr_parses_and_without_or() -> TestCaseResult {
    let expr = parse("true and false")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::And);
    prop_assert_eq!(left, &ExprAst::Literal(ExprLiteral::Bool(true)));
    prop_assert_eq!(right, &ExprAst::Literal(ExprLiteral::Bool(false)));
    Ok(())
}

#[test]
fn parse_expr_mul_binds_tighter_than_add_on_right() -> TestCaseResult {
    let expr = parse("2 * 3 + 4")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Add);
    prop_assert_eq!(right, &ExprAst::Literal(ExprLiteral::I64(4)));
    let (inner_op, _, _) = as_binary(left)?;
    prop_assert_eq!(inner_op, BinaryOp::Mul);
    Ok(())
}

#[test]
fn parse_expr_div_binds_tighter_than_sub() -> TestCaseResult {
    let expr = parse("10 - 6 / 2")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Sub);
    prop_assert_eq!(left, &ExprAst::Literal(ExprLiteral::I64(10)));
    let (inner_op, _, _) = as_binary(right)?;
    prop_assert_eq!(inner_op, BinaryOp::Div);
    Ok(())
}

#[test]
fn parse_expr_comparison_binds_tighter_than_and() -> TestCaseResult {
    let expr = parse("1 < 2 and 3 > 2")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::And);
    let (lop, _, _) = as_binary(left)?;
    prop_assert_eq!(lop, BinaryOp::Lt);
    let (rop, _, _) = as_binary(right)?;
    prop_assert_eq!(rop, BinaryOp::Gt);
    Ok(())
}

#[test]
fn parse_expr_eq_binds_tighter_than_or() -> TestCaseResult {
    let expr = parse("1 == 1 or 2 == 3")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Or);
    let (lop, _, _) = as_binary(left)?;
    prop_assert_eq!(lop, BinaryOp::Eq);
    let (rop, _, _) = as_binary(right)?;
    prop_assert_eq!(rop, BinaryOp::Eq);
    Ok(())
}

#[test]
fn parse_expr_add_binds_tighter_than_lt() -> TestCaseResult {
    let expr = parse("1 + 2 < 5")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Lt);
    prop_assert_eq!(right, &ExprAst::Literal(ExprLiteral::I64(5)));
    let (inner_op, _, _) = as_binary(left)?;
    prop_assert_eq!(inner_op, BinaryOp::Add);
    Ok(())
}

#[test]
fn parse_expr_full_precedence_tower_is_respected() -> TestCaseResult {
    let expr = parse("1 + 2 * 3 == 7 and 8 / 2 > 3")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::And);
    let (lop, _, _) = as_binary(left)?;
    prop_assert_eq!(lop, BinaryOp::Eq);
    let (rop, _, _) = as_binary(right)?;
    prop_assert_eq!(rop, BinaryOp::Gt);
    Ok(())
}

#[test]
fn parse_expr_single_parenthesized_literal() -> TestCaseResult {
    let expr = parse("(42)")?;
    prop_assert_eq!(expr, ExprAst::Literal(ExprLiteral::I64(42)));
    Ok(())
}

#[test]
fn parse_expr_double_parenthesized_literal() -> TestCaseResult {
    let expr = parse("((99))")?;
    prop_assert_eq!(expr, ExprAst::Literal(ExprLiteral::I64(99)));
    Ok(())
}

#[test]
fn parse_expr_parens_override_precedence_in_middle() -> TestCaseResult {
    let expr = parse("1 * (2 + 3)")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Mul);
    prop_assert_eq!(left, &ExprAst::Literal(ExprLiteral::I64(1)));
    let (inner_op, _, _) = as_binary(right)?;
    prop_assert_eq!(inner_op, BinaryOp::Add);
    Ok(())
}

#[test]
fn parse_expr_nested_parens_with_binary_inside() -> TestCaseResult {
    let expr = parse("((5 * 2) + (3 / 1))")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::Add);
    let (lop, _, _) = as_binary(left)?;
    prop_assert_eq!(lop, BinaryOp::Mul);
    let (rop, _, _) = as_binary(right)?;
    prop_assert_eq!(rop, BinaryOp::Div);
    Ok(())
}

#[test]
fn parse_expr_not_on_reference() -> TestCaseResult {
    let expr = parse("not $flag")?;
    let (op, inner) = as_unary(&expr)?;
    prop_assert_eq!(op, UnaryOp::Not);
    prop_assert_eq!(inner, &ExprAst::Reference(Box::from("$flag")));
    Ok(())
}

#[test]
fn parse_expr_neg_on_parenthesized_expr() -> TestCaseResult {
    let expr = parse("-(1 + 2)")?;
    let (op, inner) = as_unary(&expr)?;
    prop_assert_eq!(op, UnaryOp::Neg);
    let (inner_op, _, _) = as_binary(inner)?;
    prop_assert_eq!(inner_op, BinaryOp::Add);
    Ok(())
}

#[test]
fn parse_expr_not_on_not_is_double_negation() -> TestCaseResult {
    let expr = parse("not not false")?;
    let (op1, inner1) = as_unary(&expr)?;
    prop_assert_eq!(op1, UnaryOp::Not);
    let (op2, inner2) = as_unary(inner1)?;
    prop_assert_eq!(op2, UnaryOp::Not);
    prop_assert_eq!(inner2, &ExprAst::Literal(ExprLiteral::Bool(false)));
    Ok(())
}

#[test]
fn parse_expr_neg_on_int_creates_unary() -> TestCaseResult {
    let expr = parse("-42")?;
    let (op, inner) = as_unary(&expr)?;
    prop_assert_eq!(op, UnaryOp::Neg);
    prop_assert_eq!(inner, &ExprAst::Literal(ExprLiteral::I64(42)));
    Ok(())
}

#[test]
fn parse_expr_unary_not_with_binary_and() -> TestCaseResult {
    let expr = parse("not $a and $b")?;
    let (op, left, right) = as_binary(&expr)?;
    prop_assert_eq!(op, BinaryOp::And);
    prop_assert_eq!(right, &ExprAst::Reference(Box::from("$b")));
    let (unary_op, _) = as_unary(left)?;
    prop_assert_eq!(unary_op, UnaryOp::Not);
    Ok(())
}

#[test]
fn parse_expr_unary_neg_with_binary_mul() -> TestCaseResult {
    let expr = parse("-3 * 4")?;
    let (op, inner) = as_unary(&expr)?;
    prop_assert_eq!(op, UnaryOp::Neg);
    let (bin_op, left, right) = as_binary(inner)?;
    prop_assert_eq!(bin_op, BinaryOp::Mul);
    prop_assert_eq!(left, &ExprAst::Literal(ExprLiteral::I64(3)));
    prop_assert_eq!(right, &ExprAst::Literal(ExprLiteral::I64(4)));
    Ok(())
}

#[test]
fn parse_expr_helper_exists_arity_1() -> TestCaseResult {
    let expr = parse("exists($x)")?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::Exists);
    prop_assert_eq!(args.len(), 1);
    Ok(())
}

#[test]
fn parse_expr_helper_length_arity_1() -> TestCaseResult {
    let expr = parse("length($x)")?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::Length);
    prop_assert_eq!(args.len(), 1);
    Ok(())
}

#[test]
fn parse_expr_helper_empty_arity_1() -> TestCaseResult {
    let expr = parse("empty($x)")?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::Empty);
    prop_assert_eq!(args.len(), 1);
    Ok(())
}

#[test]
fn parse_expr_helper_sum_arity_1() -> TestCaseResult {
    let expr = parse("sum($items)")?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::Sum);
    prop_assert_eq!(args.len(), 1);
    Ok(())
}

#[test]
fn parse_expr_helper_count_arity_1() -> TestCaseResult {
    let expr = parse("count($items)")?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::Count);
    prop_assert_eq!(args.len(), 1);
    Ok(())
}

#[test]
fn parse_expr_helper_unique_arity_1() -> TestCaseResult {
    let expr = parse("unique($items)")?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::Unique);
    prop_assert_eq!(args.len(), 1);
    Ok(())
}

#[test]
fn parse_expr_helper_merge_arity_2() -> TestCaseResult {
    let expr = parse("merge($a, $b)")?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::Merge);
    prop_assert_eq!(args.len(), 2);
    Ok(())
}

#[test]
fn parse_expr_helper_append_arity_2() -> TestCaseResult {
    let expr = parse("append($list, 1)")?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::Append);
    prop_assert_eq!(args.len(), 2);
    Ok(())
}

#[test]
fn parse_expr_helper_append_if_arity_3() -> TestCaseResult {
    let expr = parse("append_if($list, 1, true)")?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::AppendIf);
    prop_assert_eq!(args.len(), 3);
    Ok(())
}

#[test]
fn parse_expr_helper_has_arity_2() -> TestCaseResult {
    let expr = parse("has($obj, $key)")?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::Has);
    prop_assert_eq!(args.len(), 2);
    Ok(())
}

#[test]
fn parse_expr_helper_starts_with_arity_2() -> TestCaseResult {
    let expr = parse("starts_with($s, \"hi\")")?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::StartsWith);
    prop_assert_eq!(args.len(), 2);
    Ok(())
}

#[test]
fn parse_expr_helper_ends_with_arity_2() -> TestCaseResult {
    let expr = parse("ends_with($s, \"lo\")")?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::EndsWith);
    prop_assert_eq!(args.len(), 2);
    Ok(())
}

#[test]
fn parse_expr_helper_with_zero_args_is_rejected() -> TestCaseResult {
    let result = parse("exists()");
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
    prop_assert_eq!(actual, 0);
    Ok(())
}

#[test]
fn parse_expr_helper_with_extra_args_is_rejected() -> TestCaseResult {
    let result = parse("exists(1, 2)");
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
    prop_assert_eq!(actual, 2);
    Ok(())
}

#[test]
fn parse_expr_helper_call_with_expr_args() -> TestCaseResult {
    let expr = parse("contains(1 + 2, 3 * 4)")?;
    let (name, args) = as_helper(&expr)?;
    prop_assert_eq!(name, ExprHelper::Contains);
    prop_assert_eq!(args.len(), 2);
    let (a0_op, _, _) = as_binary(args.first().ok_or(ExprError::UnexpectedEof)?)?;
    prop_assert_eq!(a0_op, BinaryOp::Add);
    let (a1_op, _, _) = as_binary(args.get(1).ok_or(ExprError::UnexpectedEof)?)?;
    prop_assert_eq!(a1_op, BinaryOp::Mul);
    Ok(())
}

#[test]
fn parse_expr_rejects_bare_identifier_without_parens() {
    let result = parse("foobar");
    assert!(
        matches!(result, Err(ExprError::UnexpectedToken { ref token }) if token.contains("unknown identifier"))
    );
}

#[test]
fn parse_expr_rejects_unclosed_helper_paren() {
    let result = parse("contains(1, 2");
    assert!(matches!(result, Err(ExprError::UnexpectedToken { .. })));
}

#[test]
fn parse_expr_rejects_comma_after_last_helper_arg() {
    let result = parse("contains(1,)");
    assert!(matches!(result, Err(ExprError::UnexpectedToken { .. })));
}

#[test]
fn parse_expr_rejects_only_operator() {
    let result = parse("+");
    assert!(matches!(result, Err(ExprError::UnexpectedToken { .. })));
}

#[test]
fn parse_expr_rejects_stray_dollar() {
    let result = parse("$");
    assert!(matches!(result, Err(ExprError::UnexpectedToken { .. })));
}

#[test]
fn parse_expr_rejects_leading_operator_before_literal() -> TestCaseResult {
    let result = parse("* 5");
    prop_assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "expected UnexpectedToken"
    );
    Ok(())
}

#[test]
fn parse_expr_rejects_consecutive_binary_operators() -> TestCaseResult {
    let result = parse("1 + * 2");
    prop_assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "expected UnexpectedToken"
    );
    Ok(())
}

#[test]
fn parse_expr_rejects_triple_operator_chain() -> TestCaseResult {
    let result = parse("1 + - * 2");
    prop_assert!(
        matches!(result, Err(ExprError::UnexpectedToken { .. })),
        "expected UnexpectedToken"
    );
    Ok(())
}

#[test]
fn parse_expr_parses_float_literal() -> TestCaseResult {
    let expr = parse("3.14")?;
    let finite = vb_core::FiniteF64::new(314.0 / 100.0)?;
    prop_assert_eq!(expr, ExprAst::Literal(ExprLiteral::F64(finite)));
    Ok(())
}

#[test]
fn parse_expr_parses_float_literal_with_zero_integer_part() -> TestCaseResult {
    let expr = parse("0.5")?;
    let finite = vb_core::FiniteF64::new(0.5)?;
    prop_assert_eq!(expr, ExprAst::Literal(ExprLiteral::F64(finite)));
    Ok(())
}

#[test]
fn parse_expr_parses_float_literal_large_value() -> TestCaseResult {
    let expr = parse("999.999")?;
    let finite = vb_core::FiniteF64::new(999.999)?;
    prop_assert_eq!(expr, ExprAst::Literal(ExprLiteral::F64(finite)));
    Ok(())
}

#[test]
fn parse_expr_returns_error_for_empty_input() -> TestCaseResult {
    let tokens = lex_expr("")?;
    let result = parse_expr(&tokens);
    let Err(ExprError::UnexpectedToken { token }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected UnexpectedToken".into(),
        }
        .into());
    };
    prop_assert!(
        token.contains("End"),
        "token should contain 'End', got: {token}"
    );
    Ok(())
}

#[test]
fn parse_expr_returns_unknown_helper_for_bad_helper() -> TestCaseResult {
    let result = parse("bogus_func(1)");
    let Err(ExprError::UnknownHelper { helper }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected UnknownHelper".into(),
        }
        .into());
    };
    prop_assert_eq!(helper, "bogus_func");
    Ok(())
}

#[test]
fn parse_expr_returns_wrong_arity_error_for_contains_with_one_arg() -> TestCaseResult {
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
fn parse_expr_returns_error_for_missing_right_paren() -> TestCaseResult {
    let result = parse("(1 + 2");
    let Err(ExprError::UnexpectedToken { token }) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "expected UnexpectedToken".into(),
        }
        .into());
    };
    prop_assert!(
        token.contains("right parenthesis"),
        "token should mention right parenthesis, got: {token}"
    );
    Ok(())
}

#[allow(dead_code)]
fn as_binary(expr: &ExprAst) -> crate::ExprResult<(BinaryOp, &ExprAst, &ExprAst)> {
    match expr {
        ExprAst::Binary { op, left, right } => Ok((*op, left, right)),
        other => Err(ExprError::UnexpectedToken {
            token: format!("expected binary, got {other:?}"),
        }),
    }
}

#[allow(dead_code)]
fn as_unary(expr: &ExprAst) -> crate::ExprResult<(UnaryOp, &ExprAst)> {
    match expr {
        ExprAst::Unary { op, expr } => Ok((*op, expr)),
        other => Err(ExprError::UnexpectedToken {
            token: format!("expected unary, got {other:?}"),
        }),
    }
}

#[allow(dead_code)]
fn as_helper(expr: &ExprAst) -> crate::ExprResult<(ExprHelper, &[ExprAst])> {
    match expr {
        ExprAst::Helper { name, args } => Ok((*name, args)),
        other => Err(ExprError::UnexpectedToken {
            token: format!("expected helper, got {other:?}"),
        }),
    }
}
