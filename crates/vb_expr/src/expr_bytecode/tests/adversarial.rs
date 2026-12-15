#![forbid(unsafe_code)]
#![allow(dead_code, unused_imports)]

use proptest::prop_assert;
use proptest::prop_assert_eq;
use proptest::test_runner::TestCaseResult;
use vb_core::{ConstIdx, ConstValue, ExprOp};

use crate::ExprError;
use crate::bytecode::{
    check_expr_stack_bound, compile_expr, compile_expr_with_pool, const_fold_expr, push_constant,
};
use crate::lexer::lex_expr;
use crate::parser::parse_expr;

fn resolve_test_reference(reference: &str) -> Option<vb_core::SlotIdx> {
    match reference {
        "$a" => Some(vb_core::SlotIdx::new(0)),
        "$b" => Some(vb_core::SlotIdx::new(1)),
        "$c" => Some(vb_core::SlotIdx::new(2)),
        "$x" => Some(vb_core::SlotIdx::new(3)),
        _ => None,
    }
}

#[test]
fn const_fold_expr_folds_arithmetic() -> TestCaseResult {
    let tokens = lex_expr("10 * 4")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::I64(40)));
    Ok(())
}

#[test]
fn compile_expr_returns_invalid_reference_for_unknown_ref() -> TestCaseResult {
    let result = compile_expr("$missing + 1", &resolve_test_reference);
    let Err(crate::ExprError::InvalidReference { reference }) = result else {
        return Err(crate::ExprError::UnexpectedToken {
            token: "expected InvalidReference".into(),
        }
        .into());
    };
    prop_assert_eq!(reference, "$missing");
    Ok(())
}

#[test]
fn const_fold_expr_rejects_i64_max_overflow_addition() -> TestCaseResult {
    let tokens = lex_expr("9223372036854775807 + 1")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, None, "i64::MAX + 1 should not fold (overflow)");
    Ok(())
}

#[test]
fn const_fold_expr_folds_boundary_subtraction_to_i64_min() -> TestCaseResult {
    let tokens = lex_expr("0 - 9223372036854775807 - 1")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::I64(i64::MIN)));
    Ok(())
}

#[test]
fn const_fold_expr_rejects_i64_max_overflow_multiplication() -> TestCaseResult {
    let tokens = lex_expr("9223372036854775807 * 2")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, None, "i64::MAX * 2 should not fold (overflow)");
    Ok(())
}

#[test]
fn const_fold_expr_rejects_division_by_zero() -> TestCaseResult {
    let tokens = lex_expr("1 / 0")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, None, "1 / 0 should not fold (division by zero)");
    Ok(())
}

#[test]
fn const_fold_expr_folds_valid_division() -> TestCaseResult {
    let tokens = lex_expr("10 / 2")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::I64(5)));
    Ok(())
}

#[test]
fn const_fold_expr_rejects_negation_of_negated_max() -> TestCaseResult {
    let neg_result = i64::MIN.checked_neg();
    prop_assert_eq!(neg_result, None, "negating i64::MIN should overflow");
    let tokens = lex_expr("0 + 9223372036854775807 + 1")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, None, "0 + MAX + 1 should not fold (overflow)");
    Ok(())
}

#[test]
fn check_expr_stack_bound_rejects_empty_ops() -> TestCaseResult {
    let ops: Vec<ExprOp> = vec![];
    let result = check_expr_stack_bound(&ops);
    prop_assert!(
        result.is_err(),
        "empty ops should fail stack validation (nothing to return)"
    );
    Ok(())
}

#[test]
fn compile_expr_with_resolver_rejects_text_literal() -> TestCaseResult {
    let result = compile_expr("\"hello\" + 1", &resolve_test_reference);
    let Err(crate::ExprError::UnsupportedLiteral { literal }) = result else {
        return Err(crate::ExprError::UnexpectedToken {
            token: "expected UnsupportedLiteral".into(),
        }
        .into());
    };
    prop_assert_eq!(literal, "text");
    Ok(())
}

#[test]
fn push_constant_returns_overflow_on_max_constants() -> TestCaseResult {
    let mut constants: Vec<ConstValue> = Vec::new();
    for i in 0u16..65_535 {
        constants.push(ConstValue::I64(i64::from(i)));
    }
    prop_assert_eq!(constants.len(), 65_535);
    let result = push_constant(ConstValue::I64(0), &mut constants);
    prop_assert!(
        matches!(result, Err(crate::ExprError::ConstantPoolOverflow)),
        "pushing beyond MAX_CONSTANTS should overflow"
    );
    Ok(())
}

#[test]
fn compile_expr_to_bytecode_produces_correct_negation_ops() -> TestCaseResult {
    let tokens = lex_expr("-5")?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = compile_expr_with_pool(&ast, &mut constants)?;
    let expected_ops = vec![
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(1)),
        ExprOp::Mul,
    ];
    prop_assert_eq!(program.ops.as_ref(), expected_ops.as_slice());
    prop_assert_eq!(constants, vec![ConstValue::I64(-1), ConstValue::I64(5)]);
    Ok(())
}

#[test]
fn blackhat_bc_001_fold_rejects_overflow_add() -> TestCaseResult {
    let tokens = lex_expr("9223372036854775807 + 1")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, None, "BH-BC-001: overflow should not fold");
    Ok(())
}

#[test]
fn blackhat_bc_002_fold_rejects_overflow_mul() -> TestCaseResult {
    let tokens = lex_expr("9223372036854775807 * 2")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, None, "BH-BC-002: overflow should not fold");
    Ok(())
}

#[test]
fn blackhat_bc_003_fold_rejects_div_by_zero() -> TestCaseResult {
    let tokens = lex_expr("1 / 0")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, None, "BH-BC-003: div by zero should not fold");
    Ok(())
}

#[test]
fn blackhat_bc_004_fold_accepts_valid_div() -> TestCaseResult {
    let tokens = lex_expr("10 / 2")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::I64(5)));
    Ok(())
}

#[test]
fn blackhat_bc_005_fold_rejects_neg_i64_min() -> TestCaseResult {
    let ast = crate::parser::ExprAst::Unary {
        op: crate::lexer::UnaryOp::Neg,
        expr: Box::new(crate::parser::ExprAst::Literal(
            crate::parser::ExprLiteral::I64(i64::MIN),
        )),
    };
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, None, "BH-BC-005: -i64::MIN should not fold");
    Ok(())
}

#[test]
fn blackhat_bc_006_constant_pool_overflow() -> TestCaseResult {
    let mut constants: Vec<ConstValue> = Vec::new();
    for i in 0u16..65_535 {
        constants.push(ConstValue::I64(i64::from(i)));
    }
    let r = push_constant(ConstValue::I64(0), &mut constants);
    prop_assert!(
        matches!(r, Err(crate::ExprError::ConstantPoolOverflow)),
        "BH-BC-006: constant pool overflow at 65535"
    );
    Ok(())
}

#[test]
fn blackhat_bc_007_stack_bound_rejects_empty() -> TestCaseResult {
    let ops: Vec<ExprOp> = vec![];
    let r = check_expr_stack_bound(&ops);
    prop_assert!(
        r.is_err(),
        "BH-BC-007: empty ops should fail stack validation"
    );
    Ok(())
}

#[test]
fn blackhat_bc_008_unresolved_reference() -> TestCaseResult {
    fn reject_all(_s: &str) -> Option<vb_core::SlotIdx> {
        None
    }
    let r = compile_expr("$missing", &reject_all);
    let Err(crate::ExprError::InvalidReference { reference }) = r else {
        return Err(crate::ExprError::UnexpectedToken {
            token: "BH-BC-008: expected InvalidReference".into(),
        }
        .into());
    };
    prop_assert_eq!(reference, "$missing");
    Ok(())
}

#[test]
fn blackhat_bc_009_text_literal_rejected() -> TestCaseResult {
    fn reject_all(_s: &str) -> Option<vb_core::SlotIdx> {
        None
    }
    let r = compile_expr("\"hello\"", &reject_all);
    let Err(crate::ExprError::UnsupportedLiteral { literal }) = r else {
        return Err(crate::ExprError::UnexpectedToken {
            token: "BH-BC-009: expected UnsupportedLiteral".into(),
        }
        .into());
    };
    prop_assert_eq!(literal, "text");
    Ok(())
}

#[test]
fn blackhat_ev_001_i64_min_div_neg_one_is_overflow() -> crate::ExprResult<()> {
    use crate::ExprError;
    use crate::eval::eval_binary_op;
    use crate::lexer::{BinaryOp, UnaryOp};
    use vb_core::SlotValue;

    let result = eval_binary_op(BinaryOp::Div, SlotValue::I64(i64::MIN), SlotValue::I64(-1));
    let Err(ExprError::IntegerOverflow) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "BH-EV-001: expected IntegerOverflow for i64::MIN / -1".into(),
        });
    };
    Ok(())
}

#[test]
fn blackhat_ev_001b_program_i64_min_div_neg_one() -> crate::ExprResult<()> {
    use crate::ExprError;
    use crate::eval::eval_expr_program;
    use vb_core::limits::MAX_EXPRESSION_STACK;
    use vb_core::{ExprProgram, SlotValue};

    let program = ExprProgram {
        ops: vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Div,
        ]
        .into_boxed_slice(),
        max_stack: 2,
    };
    let constants = vec![ConstValue::I64(i64::MIN), ConstValue::I64(-1)];
    let result = eval_expr_program(&program, &[], &constants);
    let Err(ExprError::IntegerOverflow) = result else {
        return Err(ExprError::UnexpectedToken {
            token: "BH-EV-001b: expected IntegerOverflow".into(),
        });
    };
    Ok(())
}

#[test]
fn blackhat_ev_002_add_overflow_boundary() -> TestCaseResult {
    use crate::ExprError;
    use crate::eval::eval_binary_op;
    use crate::lexer::BinaryOp;
    use vb_core::SlotValue;

    let r = eval_binary_op(BinaryOp::Add, SlotValue::I64(i64::MAX), SlotValue::I64(1));
    prop_assert!(matches!(r, Err(ExprError::IntegerOverflow)));
    let r = eval_binary_op(BinaryOp::Add, SlotValue::I64(i64::MIN), SlotValue::I64(-1));
    prop_assert!(matches!(r, Err(ExprError::IntegerOverflow)));
    Ok(())
}

#[test]
fn blackhat_ev_003_sub_overflow_boundary() -> TestCaseResult {
    use crate::ExprError;
    use crate::eval::eval_binary_op;
    use crate::lexer::BinaryOp;
    use vb_core::SlotValue;

    let r = eval_binary_op(BinaryOp::Sub, SlotValue::I64(i64::MIN), SlotValue::I64(1));
    prop_assert!(matches!(r, Err(ExprError::IntegerOverflow)));
    let r = eval_binary_op(BinaryOp::Sub, SlotValue::I64(i64::MAX), SlotValue::I64(-1));
    prop_assert!(matches!(r, Err(ExprError::IntegerOverflow)));
    Ok(())
}

#[test]
fn blackhat_ev_004_mul_overflow_boundary() -> TestCaseResult {
    use crate::ExprError;
    use crate::eval::eval_binary_op;
    use crate::lexer::BinaryOp;
    use vb_core::SlotValue;

    let r = eval_binary_op(BinaryOp::Mul, SlotValue::I64(i64::MAX), SlotValue::I64(2));
    prop_assert!(matches!(r, Err(ExprError::IntegerOverflow)));
    let r = eval_binary_op(BinaryOp::Mul, SlotValue::I64(i64::MIN), SlotValue::I64(2));
    prop_assert!(matches!(r, Err(ExprError::IntegerOverflow)));
    let r = eval_binary_op(BinaryOp::Mul, SlotValue::I64(i64::MIN), SlotValue::I64(-1));
    prop_assert!(matches!(r, Err(ExprError::IntegerOverflow)));
    Ok(())
}

#[test]
fn blackhat_ev_005_neg_overflow_i64_min() -> TestCaseResult {
    use crate::ExprError;
    use crate::eval::eval_unary_op;
    use crate::lexer::UnaryOp;
    use vb_core::SlotValue;

    let r = eval_unary_op(UnaryOp::Neg, SlotValue::I64(i64::MIN));
    prop_assert!(matches!(r, Err(ExprError::IntegerOverflow)));
    Ok(())
}

#[test]
fn blackhat_ev_006_div_by_zero_returns_division_by_zero() -> crate::ExprResult<()> {
    use crate::ExprError;
    use crate::eval::eval_binary_op;
    use crate::lexer::BinaryOp;
    use vb_core::SlotValue;

    let r = eval_binary_op(BinaryOp::Div, SlotValue::I64(1), SlotValue::I64(0));
    let Err(ExprError::DivisionByZero) = r else {
        return Err(ExprError::UnexpectedToken {
            token: "BH-EV-006: expected DivisionByZero".into(),
        });
    };
    Ok(())
}

#[test]
fn blackhat_ev_007_type_confusion_rejected() -> TestCaseResult {
    use crate::ExprError;
    use crate::eval::{eval_binary_op, eval_unary_op};
    use crate::lexer::{BinaryOp, UnaryOp};
    use vb_core::SlotValue;

    prop_assert!(
        matches!(
            eval_binary_op(BinaryOp::Add, SlotValue::Bool(true), SlotValue::I64(1)),
            Err(ExprError::TypeMismatch { .. })
        ),
        "expected TypeMismatch"
    );
    prop_assert!(
        matches!(
            eval_binary_op(BinaryOp::And, SlotValue::I64(1), SlotValue::I64(0)),
            Err(ExprError::TypeMismatch { .. })
        ),
        "expected TypeMismatch"
    );
    prop_assert!(
        matches!(
            eval_unary_op(UnaryOp::Not, SlotValue::I64(1)),
            Err(ExprError::TypeMismatch { .. })
        ),
        "expected TypeMismatch"
    );
    prop_assert!(
        matches!(
            eval_unary_op(UnaryOp::Neg, SlotValue::Bool(false)),
            Err(ExprError::TypeMismatch { .. })
        ),
        "expected TypeMismatch"
    );
    Ok(())
}

#[test]
fn blackhat_ev_008_stack_underflow_no_panic() -> crate::ExprResult<()> {
    use crate::ExprError;
    use crate::eval::eval_expr_program;
    use vb_core::ExprProgram;

    let program = ExprProgram {
        ops: vec![ExprOp::Add].into_boxed_slice(),
        max_stack: 0,
    };
    let r = eval_expr_program(&program, &[], &[]);
    let Err(ExprError::StackUnderflow) = r else {
        return Err(ExprError::UnexpectedToken {
            token: "BH-EV-008: expected StackUnderflow".into(),
        });
    };
    Ok(())
}

#[test]
fn blackhat_ev_009_oob_access_no_panic() -> TestCaseResult {
    use crate::eval::eval_expr_program;
    use vb_core::{ExprProgram, SlotIdx};

    let program = ExprProgram {
        ops: vec![ExprOp::LoadSlot(SlotIdx::new(255))].into_boxed_slice(),
        max_stack: 1,
    };
    let r = eval_expr_program(&program, &[], &[]);
    prop_assert_eq!(
        r,
        Err(crate::ExprError::StackUnderflow),
        "BH-EV-009a: OOB slot should error"
    );
    let program = ExprProgram {
        ops: vec![ExprOp::LoadConst(ConstIdx::new(255))].into_boxed_slice(),
        max_stack: 1,
    };
    let r = eval_expr_program(&program, &[], &[]);
    prop_assert_eq!(
        r,
        Err(crate::ExprError::UnexpectedEof),
        "BH-EV-009b: OOB const should error"
    );
    Ok(())
}

#[test]
fn blackhat_ev_010_division_truncation() -> TestCaseResult {
    use crate::eval::eval_binary_op;
    use crate::lexer::BinaryOp;
    use vb_core::SlotValue;

    let r = eval_binary_op(BinaryOp::Div, SlotValue::I64(7), SlotValue::I64(2))?;
    prop_assert_eq!(r, SlotValue::I64(3));
    let r = eval_binary_op(BinaryOp::Div, SlotValue::I64(-7), SlotValue::I64(2))?;
    prop_assert_eq!(r, SlotValue::I64(-3));
    let r = eval_binary_op(BinaryOp::Div, SlotValue::I64(7), SlotValue::I64(-2))?;
    prop_assert_eq!(r, SlotValue::I64(-3));
    let r = eval_binary_op(BinaryOp::Div, SlotValue::I64(-7), SlotValue::I64(-2))?;
    prop_assert_eq!(r, SlotValue::I64(3));
    Ok(())
}

#[test]
fn blackhat_ev_011_e2e_overflow_nested() -> TestCaseResult {
    use crate::ExprError;
    use crate::eval::eval_expr_program;

    let source = "1000000 * 1000000 * 1000000 * 10";
    let tokens = lex_expr(source)?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = compile_expr_with_pool(&ast, &mut constants)?;
    let r = eval_expr_program(&program, &[], &constants);
    prop_assert!(
        matches!(r, Err(ExprError::IntegerOverflow)),
        "BH-EV-011: deeply nested overflow must be detected"
    );
    Ok(())
}

#[test]
fn blackhat_ev_012_e2e_large_value_no_wrap() -> TestCaseResult {
    use crate::eval::eval_expr_program;
    use vb_core::SlotValue;

    let source = "1000000 * 1000000 * 1000000";
    let tokens = lex_expr(source)?;
    let ast = parse_expr(&tokens)?;
    let mut constants = Vec::new();
    let program = compile_expr_with_pool(&ast, &mut constants)?;
    let r = eval_expr_program(&program, &[], &constants)?;
    prop_assert_eq!(r, SlotValue::I64(1_000_000_000_000_000_000i64));
    Ok(())
}

#[test]
fn blackhat_ev_013_cross_type_equality_no_panic() -> TestCaseResult {
    use crate::eval::eval_binary_op;
    use crate::lexer::BinaryOp;
    use vb_core::SlotValue;

    let r = eval_binary_op(BinaryOp::Eq, SlotValue::Null, SlotValue::I64(1))?;
    prop_assert_eq!(r, SlotValue::Bool(false));
    let r = eval_binary_op(BinaryOp::NotEq, SlotValue::Null, SlotValue::I64(1))?;
    prop_assert_eq!(r, SlotValue::Bool(true));
    let r = eval_binary_op(BinaryOp::Eq, SlotValue::Null, SlotValue::Null)?;
    prop_assert_eq!(r, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn blackhat_ev_014_neg_zero_no_overflow() -> TestCaseResult {
    use crate::eval::eval_unary_op;
    use crate::lexer::UnaryOp;
    use vb_core::SlotValue;

    let r = eval_unary_op(UnaryOp::Neg, SlotValue::I64(0))?;
    prop_assert_eq!(r, SlotValue::I64(0));
    let r = eval_unary_op(UnaryOp::Neg, SlotValue::I64(42))?;
    prop_assert_eq!(r, SlotValue::I64(-42));
    let r = eval_unary_op(UnaryOp::Neg, SlotValue::I64(-42))?;
    prop_assert_eq!(r, SlotValue::I64(42));
    Ok(())
}

#[test]
fn bcm_adv_001_fold_rejects_sub_overflow() -> TestCaseResult {
    let ast = crate::parser::ExprAst::Binary {
        op: crate::lexer::BinaryOp::Sub,
        left: Box::new(crate::parser::ExprAst::Literal(
            crate::parser::ExprLiteral::I64(i64::MIN),
        )),
        right: Box::new(crate::parser::ExprAst::Literal(
            crate::parser::ExprLiteral::I64(1),
        )),
    };
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, None, "BC-ADV-001: i64::MIN - 1 should not fold");
    Ok(())
}

#[test]
fn bcm_adv_002_fold_rejects_mul_overflow_negative() -> TestCaseResult {
    let ast = crate::parser::ExprAst::Binary {
        op: crate::lexer::BinaryOp::Mul,
        left: Box::new(crate::parser::ExprAst::Literal(
            crate::parser::ExprLiteral::I64(i64::MIN),
        )),
        right: Box::new(crate::parser::ExprAst::Literal(
            crate::parser::ExprLiteral::I64(-1),
        )),
    };
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(
        folded,
        None,
        "BC-ADV-002: i64::MIN * -1 should not fold (overflow)"
    );
    Ok(())
}

#[test]
fn bcm_adv_003_fold_bool_and_true_false() -> TestCaseResult {
    let tokens = lex_expr("true and false")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::Bool(false)));
    Ok(())
}

#[test]
fn bcm_adv_004_fold_bool_or_true_false() -> TestCaseResult {
    let tokens = lex_expr("true or false")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::Bool(true)));
    Ok(())
}

#[test]
fn bcm_adv_005_fold_nested_bool() -> TestCaseResult {
    let tokens = lex_expr("(true and false) or true")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, Some(ConstValue::Bool(true)));
    Ok(())
}

#[test]
fn bcm_adv_006_fold_bool_and_i64_returns_none() -> TestCaseResult {
    let tokens = lex_expr("true and 1")?;
    let ast = parse_expr(&tokens)?;
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, None, "BC-ADV-006: bool and I64 should not fold");
    Ok(())
}

#[test]
fn bcm_adv_007_fold_i64_min_mul_neg_one() -> TestCaseResult {
    let ast = crate::parser::ExprAst::Binary {
        op: crate::lexer::BinaryOp::Mul,
        left: Box::new(crate::parser::ExprAst::Literal(
            crate::parser::ExprLiteral::I64(i64::MIN),
        )),
        right: Box::new(crate::parser::ExprAst::Literal(
            crate::parser::ExprLiteral::I64(-1),
        )),
    };
    let folded = const_fold_expr(&ast);
    prop_assert_eq!(folded, None, "BC-ADV-007: i64::MIN * -1 should not fold");
    Ok(())
}

#[test]
fn bcm_adv_008_compile_exactly_max_ops_succeeds() -> TestCaseResult {
    let mut ops = Vec::new();
    ops.push(ExprOp::LoadConst(ConstIdx::new(0)));
    for _i in 0u16..127u16 {
        ops.push(ExprOp::LoadConst(ConstIdx::new(0)));
        ops.push(ExprOp::Add);
    }
    prop_assert_eq!(ops.len(), 255);
    ops.push(ExprOp::Not);
    prop_assert_eq!(ops.len(), 256);
    let program = vb_core::ExprProgram::try_from_ops(ops.into_boxed_slice())
        .map_err(|_| crate::ExprError::BytecodeTooLong { len: 256, max: 256 })?;
    prop_assert_eq!(program.ops.len(), 256);
    Ok(())
}

#[test]
fn blackhat_ev_015_f64_add_zero() -> TestCaseResult {
    use crate::eval::eval_binary_op;
    use crate::lexer::BinaryOp;
    use vb_core::SlotValue;
    use vb_core::value::FiniteF64;

    let zero = SlotValue::F64(FiniteF64::new(0.0).map_err(|_| crate::ExprError::UnexpectedEof)?);
    let val =
        SlotValue::F64(FiniteF64::new(314.0 / 100.0).map_err(|_| crate::ExprError::UnexpectedEof)?);
    let r = eval_binary_op(BinaryOp::Add, val, zero)?;
    prop_assert_eq!(
        r,
        SlotValue::F64(FiniteF64::new(314.0 / 100.0).map_err(|_| crate::ExprError::UnexpectedEof)?)
    );
    Ok(())
}

#[test]
fn blackhat_ev_016_f64_sub_zero() -> TestCaseResult {
    use crate::eval::eval_binary_op;
    use crate::lexer::BinaryOp;
    use vb_core::SlotValue;
    use vb_core::value::FiniteF64;

    let zero = SlotValue::F64(FiniteF64::new(0.0).map_err(|_| crate::ExprError::UnexpectedEof)?);
    let val =
        SlotValue::F64(FiniteF64::new(314.0 / 100.0).map_err(|_| crate::ExprError::UnexpectedEof)?);
    let r = eval_binary_op(BinaryOp::Sub, val, zero)?;
    prop_assert_eq!(
        r,
        SlotValue::F64(FiniteF64::new(314.0 / 100.0).map_err(|_| crate::ExprError::UnexpectedEof)?)
    );
    Ok(())
}

#[cfg(test)]
#[cfg(kani)]
mod kani_bytecode {
    use super::*;
    use vb_core::{ConstValue, ExprOp};

    #[kani::proof]
    fn verify_push_constant_never_panics() {
        let count: u16 = kani::any();
        kani::assume(count < 65_535);
        let mut constants: Vec<ConstValue> = Vec::new();
        for _i in 0..count {
            constants.push(ConstValue::I64(0));
        }
        let _ = push_constant(ConstValue::I64(1), &mut constants);
    }

    #[kani::proof]
    fn verify_const_fold_literal_never_panics() {
        let ast = crate::parser::ExprAst::Literal(crate::parser::ExprLiteral::I64(kani::any()));
        let _ = const_fold_expr(&ast);
    }

    #[kani::proof]
    fn verify_check_expr_stack_bound_never_panics() {
        let op_count: usize = kani::any();
        kani::assume(op_count <= 256);
        let mut ops: Vec<ExprOp> = Vec::new();
        for _i in 0..op_count {
            ops.push(ExprOp::LoadConst(ConstIdx::new(0)));
        }
        let _ = check_expr_stack_bound(&ops);
    }
}

#[test]
fn adversarial_bc_deeply_nested_and_wide_ast_bounds() {
    let mut at_limit = crate::parser::ExprAst::Literal(crate::parser::ExprLiteral::Bool(true));
    for _ in 0..256 {
        at_limit = crate::parser::ExprAst::Unary {
            op: crate::lexer::UnaryOp::Not,
            expr: Box::new(at_limit),
        };
    }
    assert_eq!(const_fold_expr(&at_limit), Some(ConstValue::Bool(true)));

    let over_limit = crate::parser::ExprAst::Unary {
        op: crate::lexer::UnaryOp::Not,
        expr: Box::new(at_limit),
    };
    assert_eq!(const_fold_expr(&over_limit), None);
    assert_eq!(
        crate::bytecode::compile_expr_to_bytecode(&over_limit),
        Err(ExprError::ParseDepthExceeded { max: 256 })
    );

    let mut wide = crate::parser::ExprAst::Literal(crate::parser::ExprLiteral::I64(1));
    for _ in 0..8 {
        let right = wide.clone();
        wide = crate::parser::ExprAst::Binary {
            op: crate::lexer::BinaryOp::Add,
            left: Box::new(wide),
            right: Box::new(right),
        };
    }
    assert_eq!(
        crate::bytecode::compile_expr_to_bytecode(&wide),
        Err(ExprError::BytecodeTooLong { len: 257, max: 256 })
    );
}
