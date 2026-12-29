#![forbid(unsafe_code)]

use crate::ExprError;
use crate::eval::{BinaryOp, eval_binary_op};
use vb_core::SlotValue;
use vb_core::value::FiniteF64;

#[kani::proof]
#[kani::unwind(4)]
fn kani_f64_div_by_zero_returns_non_finite_float() {
    let dividend_f64: f64 = kani::any();
    kani::assume(dividend_f64.is_finite());
    kani::assume(dividend_f64 != 0.0);

    let dividend = FiniteF64::new(dividend_f64).unwrap();

    let divisor = FiniteF64::new(0.0_f64).unwrap();

    let result = eval_binary_op(
        BinaryOp::Div,
        SlotValue::F64(dividend),
        SlotValue::F64(divisor),
    );

    assert!(
        result.is_err(),
        "F64/non-zero-finite/0 must return an error (Inf from IEEE 754 → NonFiniteFloat)"
    );
    let Err(e) = result else { return };

    assert!(
        matches!(e, ExprError::NonFiniteFloat),
        "F64/0 must return NonFiniteFloat, not DivisionByZero. Got: {:?}",
        e
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_f64_div_by_nonzero_finite_succeeds() {
    let dividend_f64: f64 = kani::any();
    let divisor_f64: f64 = kani::any();

    kani::assume(dividend_f64.is_finite());
    kani::assume(divisor_f64.is_finite());
    kani::assume(divisor_f64 != 0.0);
    kani::assume(dividend_f64.abs() <= f64::MAX / 2.0);
    kani::assume(divisor_f64.abs() >= 1.0);

    let dividend = FiniteF64::new(dividend_f64).unwrap();
    let divisor = FiniteF64::new(divisor_f64).unwrap();

    let result = eval_binary_op(
        BinaryOp::Div,
        SlotValue::F64(dividend),
        SlotValue::F64(divisor),
    );

    assert!(
        matches!(&result, Ok(SlotValue::F64(_))),
        "F64/non-zero-finite must return F64. Got: {:?}",
        result
    );
    let Ok(SlotValue::F64(f)) = result else {
        return;
    };

    assert!(
        f.get().is_finite(),
        "F64/non-zero-finite quotient must be finite. Got: {:?}",
        f.get()
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_i64_div_by_zero_returns_division_by_zero() {
    let dividend: i64 = kani::any();
    let divisor: i64 = kani::any();
    kani::assume(divisor == 0);

    let result = eval_binary_op(
        BinaryOp::Div,
        SlotValue::I64(dividend),
        SlotValue::I64(divisor),
    );

    assert!(result.is_err(), "I64/0 must return an error");
    let Err(e) = result else { return };
    assert!(
        matches!(e, ExprError::DivisionByZero),
        "I64/0 must return DivisionByZero, not NonFiniteFloat. Got: {:?}",
        e
    );
}
