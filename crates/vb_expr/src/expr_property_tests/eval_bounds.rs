use crate::eval::{eval_binary_op, eval_unary_op};
use crate::lexer::{BinaryOp, UnaryOp};
use vb_core::value::FiniteF64;
use vb_core::{ExprOp, SlotValue};

use proptest::prelude::*;

#[test]
fn be_check_expr_stack_bound_rejects_100_loads_no_pop() {
    let ops: Vec<ExprOp> = (0..100)
        .map(|i| ExprOp::LoadConst(vb_core::ConstIdx::new(i as u16 % 256)))
        .collect();
    let result = crate::bytecode::check_expr_stack_bound(&ops);
    assert!(
        result.is_err(),
        "100 LoadConst ops with no pops must be rejected"
    );
}

#[test]
fn be_check_expr_stack_bound_accepts_proper_program_depth_2() {
    let ops = vec![
        ExprOp::LoadConst(vb_core::ConstIdx::new(0)),
        ExprOp::LoadConst(vb_core::ConstIdx::new(1)),
        ExprOp::Add,
    ];
    let result = crate::bytecode::check_expr_stack_bound(&ops);
    assert!(
        result.is_ok(),
        "proper program with max depth 2 should be accepted"
    );
}

#[test]
fn be_check_expr_stack_bound_rejects_too_many_ops() {
    let ops: Vec<ExprOp> = (0..300)
        .map(|i| ExprOp::LoadConst(vb_core::ConstIdx::new(i as u16 % 256)))
        .collect();
    let result = crate::bytecode::check_expr_stack_bound(&ops);
    assert!(
        result.is_err(),
        "300 ops must be rejected (exceeds MAX_EXPRESSION_OPS)"
    );
}

#[test]
fn be_not_operation_depth_is_one() {
    let ops = vec![ExprOp::LoadConst(vb_core::ConstIdx::new(0)), ExprOp::Not];
    let result = crate::bytecode::check_expr_stack_bound(&ops);
    assert!(result.is_ok());
}

#[test]
fn be_division_depth_is_two() {
    let ops = vec![
        ExprOp::LoadConst(vb_core::ConstIdx::new(10)),
        ExprOp::LoadConst(vb_core::ConstIdx::new(2)),
        ExprOp::Div,
    ];
    let result = crate::bytecode::check_expr_stack_bound(&ops);
    assert!(result.is_ok());
}

proptest! {
    #[test]
    fn be_eval_add_i64_plus_f64_promotes(i in any::<i64>()) {
        let f64_val = FiniteF64::new(1.5).expect("valid finite f64");
        let result = eval_binary_op(
            BinaryOp::Add,
            SlotValue::I64(i),
            SlotValue::F64(f64_val),
        );
        prop_assert_eq!(result, FiniteF64::new(FiniteF64::from_i64(i).get() + 1.5).map(SlotValue::F64).map_err(crate::ExprError::from));
    }

    #[test]
    fn be_eval_sub_f64_minus_i64_promotes(i in any::<i64>()) {
        let f64_val = FiniteF64::new(1.5).expect("valid finite f64");
        let result = eval_binary_op(
            BinaryOp::Sub,
            SlotValue::F64(f64_val),
            SlotValue::I64(i),
        );
        prop_assert_eq!(result, FiniteF64::new(1.5 - FiniteF64::from_i64(i).get()).map(SlotValue::F64).map_err(crate::ExprError::from));
    }
}

proptest! {
    #[test]
    fn be_eval_neg_bool_returns_type_mismatch(val in proptest::bool::ANY) {
        let result = eval_unary_op(UnaryOp::Neg, SlotValue::Bool(val));
        let is_type_mismatch = matches!(result, Err(crate::ExprError::TypeMismatch { .. }));
        prop_assert!(is_type_mismatch);
    }
}

proptest! {
    #[test]
    fn be_eval_and_with_non_bool_left_returns_type_mismatch(val in any::<i64>()) {
        let result = eval_binary_op(
            BinaryOp::And,
            SlotValue::I64(val),
            SlotValue::Bool(true),
        );
        let is_type_mismatch = matches!(result, Err(crate::ExprError::TypeMismatch { .. }));
        prop_assert!(is_type_mismatch);
    }

    #[test]
    fn be_eval_or_with_non_bool_right_returns_type_mismatch(val in any::<i64>()) {
        let result = eval_binary_op(
            BinaryOp::Or,
            SlotValue::Bool(true),
            SlotValue::I64(val),
        );
        let is_type_mismatch = matches!(result, Err(crate::ExprError::TypeMismatch { .. }));
        prop_assert!(is_type_mismatch);
    }
}

proptest! {
    #[test]
    fn be_eval_gt_i64_is_correct(a: i64, b: i64) {
        let result = eval_binary_op(BinaryOp::Gt, SlotValue::I64(a), SlotValue::I64(b))
            .expect("gt should not overflow");
        match result {
            SlotValue::Bool(b_vec) => prop_assert_eq!(b_vec, a > b),
            _other => prop_assert!(false),
        }
    }

    #[test]
    fn be_eval_gte_i64_is_correct(a: i64, b: i64) {
        let result = eval_binary_op(BinaryOp::Gte, SlotValue::I64(a), SlotValue::I64(b))
            .expect("gte should not overflow");
        match result {
            SlotValue::Bool(b_vec) => prop_assert_eq!(b_vec, a >= b),
            _other => prop_assert!(false),
        }
    }

    #[test]
    fn be_eval_lt_i64_is_correct(a: i64, b: i64) {
        let result = eval_binary_op(BinaryOp::Lt, SlotValue::I64(a), SlotValue::I64(b))
            .expect("lt should not overflow");
        match result {
            SlotValue::Bool(b_vec) => prop_assert_eq!(b_vec, a < b),
            _other => prop_assert!(false),
        }
    }

    #[test]
    fn be_eval_lte_i64_is_correct(a: i64, b: i64) {
        let result = eval_binary_op(BinaryOp::Lte, SlotValue::I64(a), SlotValue::I64(b))
            .expect("lte should not overflow");
        match result {
            SlotValue::Bool(b_vec) => prop_assert_eq!(b_vec, a <= b),
            _other => prop_assert!(false),
        }
    }

    #[test]
    fn be_eval_eq_i64_is_correct(a: i64, b: i64) {
        let result = eval_binary_op(BinaryOp::Eq, SlotValue::I64(a), SlotValue::I64(b))
            .expect("eq should not overflow");
        match result {
            SlotValue::Bool(b_vec) => prop_assert_eq!(b_vec, a == b),
            _other => prop_assert!(false),
        }
    }

    #[test]
    fn be_eval_noteq_i64_is_correct(a: i64, b: i64) {
        let result = eval_binary_op(BinaryOp::NotEq, SlotValue::I64(a), SlotValue::I64(b))
            .expect("noteq should not overflow");
        match result {
            SlotValue::Bool(b_vec) => prop_assert_eq!(b_vec, a != b),
            _other => prop_assert!(false),
        }
    }
}
