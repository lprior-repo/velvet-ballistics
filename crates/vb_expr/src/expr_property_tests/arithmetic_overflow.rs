use crate::eval::{eval_binary_op, eval_unary_op};
use crate::lexer::{BinaryOp, UnaryOp};
use vb_core::SlotValue;
use vb_core::value::FiniteF64;

use proptest::prelude::*;

proptest! {
    #[test]
    fn ao_add_i64_max_plus_one_returns_overflow(_unit in Just(())) {
        let result = eval_binary_op(BinaryOp::Add, SlotValue::I64(i64::MAX), SlotValue::I64(1));
        prop_assert!(matches!(result, Err(crate::ExprError::IntegerOverflow)));
    }

    #[test]
    fn ao_add_i64_min_minus_one_returns_overflow(_unit in Just(())) {
        let result = eval_binary_op(BinaryOp::Add, SlotValue::I64(i64::MIN), SlotValue::I64(-1));
        prop_assert!(matches!(result, Err(crate::ExprError::IntegerOverflow)));
    }
}

proptest! {
    #[test]
    fn ao_sub_i64_min_minus_one_returns_overflow(_unit in Just(())) {
        let result = eval_binary_op(BinaryOp::Sub, SlotValue::I64(i64::MIN), SlotValue::I64(1));
        prop_assert!(matches!(result, Err(crate::ExprError::IntegerOverflow)));
    }
}

proptest! {
    #[test]
    fn ao_mul_i64_max_times_two_returns_overflow(_unit in Just(())) {
        let result = eval_binary_op(BinaryOp::Mul, SlotValue::I64(i64::MAX / 2 + 1), SlotValue::I64(2));
        prop_assert!(matches!(result, Err(crate::ExprError::IntegerOverflow)));
    }
}

proptest! {
    #[test]
    fn ao_neg_i64_min_returns_overflow(_unit in Just(())) {
        let result = eval_unary_op(UnaryOp::Neg, SlotValue::I64(i64::MIN));
        prop_assert!(matches!(result, Err(crate::ExprError::IntegerOverflow)));
    }
}

proptest! {
    #[test]
    fn ao_div_by_zero_returns_division_by_zero(val in any::<i64>()) {
        prop_assume!(val != 0);
        let result = eval_binary_op(BinaryOp::Div, SlotValue::I64(val), SlotValue::I64(0));
        prop_assert!(matches!(result, Err(crate::ExprError::DivisionByZero)));
    }
}

proptest! {
    #[test]
    fn ao_div_i64_min_by_neg_one_returns_overflow(_unit in Just(())) {
        let result = eval_binary_op(BinaryOp::Div, SlotValue::I64(i64::MIN), SlotValue::I64(-1));
        prop_assert!(matches!(result, Err(crate::ExprError::IntegerOverflow)));
    }
}

proptest! {
    #[test]
    fn ao_neg_f64_zero_neg_zero(_unit in Just(())) {
        let result = eval_unary_op(UnaryOp::Neg, SlotValue::F64(FiniteF64::new(-0.0).unwrap()));
        prop_assert_eq!(result, Ok(SlotValue::F64(FiniteF64::new(0.0).unwrap())));
    }
}

proptest! {
    #[test]
    fn ao_binary_op_add_i64_overflow_returns_error(_unit in Just(())) {
        let result = eval_binary_op(
            BinaryOp::Add,
            SlotValue::I64(i64::MAX),
            SlotValue::I64(1)
        );
        prop_assert!(matches!(result, Err(crate::ExprError::IntegerOverflow)));
    }

    #[test]
    fn ao_binary_op_div_by_zero_returns_error(val in any::<i64>()) {
        prop_assume!(val != 0);
        let result = eval_binary_op(
            BinaryOp::Div,
            SlotValue::I64(val),
            SlotValue::I64(0)
        );
        prop_assert!(matches!(result, Err(crate::ExprError::DivisionByZero)));
    }
}
