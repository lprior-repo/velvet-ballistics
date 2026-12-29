#![forbid(unsafe_code)]

use crate::eval::{BinaryOp, UnaryOp, eval_binary_op, eval_unary_op};
use vb_core::SlotValue;
use vb_core::value::FiniteF64;

#[kani::proof]
#[kani::unwind(4)]
fn kani_f64_add_preserves_finiteness() {
    let left_f64: f64 = kani::any();
    let right_f64: f64 = kani::any();

    kani::assume(left_f64.is_finite());
    kani::assume(right_f64.is_finite());
    kani::assume(left_f64.abs() <= f64::MAX / 2.0);
    kani::assume(right_f64.abs() <= f64::MAX / 2.0);

    let left = FiniteF64::new(left_f64).unwrap();
    let right = FiniteF64::new(right_f64).unwrap();

    let result = eval_binary_op(BinaryOp::Add, SlotValue::F64(left), SlotValue::F64(right));

    assert!(
        matches!(&result, Ok(SlotValue::F64(_))),
        "eval_add_op with bounded finite inputs must return F64"
    );
    let Ok(SlotValue::F64(f)) = result else {
        return;
    };
    assert!(
        f.get().is_finite(),
        "eval_add_op of two bounded finite f64s must produce finite f64"
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_f64_sub_preserves_finiteness() {
    let left_f64: f64 = kani::any();
    let right_f64: f64 = kani::any();

    kani::assume(left_f64.is_finite());
    kani::assume(right_f64.is_finite());
    kani::assume(left_f64.abs() <= f64::MAX / 2.0);
    kani::assume(right_f64.abs() <= f64::MAX / 2.0);

    let left = FiniteF64::new(left_f64).unwrap();
    let right = FiniteF64::new(right_f64).unwrap();

    let result = eval_binary_op(BinaryOp::Sub, SlotValue::F64(left), SlotValue::F64(right));

    assert!(
        matches!(&result, Ok(SlotValue::F64(_))),
        "eval_sub_op with bounded finite inputs must return F64"
    );
    let Ok(SlotValue::F64(f)) = result else {
        return;
    };
    assert!(
        f.get().is_finite(),
        "eval_sub_op of two bounded finite f64s must produce finite f64"
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_f64_mul_preserves_finiteness() {
    let left_f64: f64 = kani::any();
    let right_f64: f64 = kani::any();

    kani::assume(left_f64.is_finite());
    kani::assume(right_f64.is_finite());
    let max_sqrt = (f64::MAX / 2.0).sqrt();
    kani::assume(left_f64.abs() <= max_sqrt);
    kani::assume(right_f64.abs() <= max_sqrt);

    let left = FiniteF64::new(left_f64).unwrap();
    let right = FiniteF64::new(right_f64).unwrap();

    let result = eval_binary_op(BinaryOp::Mul, SlotValue::F64(left), SlotValue::F64(right));

    assert!(
        matches!(&result, Ok(SlotValue::F64(_))),
        "eval_mul_op with bounded finite inputs must return F64"
    );
    let Ok(SlotValue::F64(f)) = result else {
        return;
    };
    assert!(
        f.get().is_finite(),
        "eval_mul_op of two bounded finite f64s must produce finite f64"
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_f64_neg_preserves_finiteness() {
    let val_f64: f64 = kani::any();
    kani::assume(val_f64.is_finite());

    let val = FiniteF64::new(val_f64).unwrap();

    let result = eval_unary_op(UnaryOp::Neg, SlotValue::F64(val));

    assert!(
        matches!(&result, Ok(SlotValue::F64(_))),
        "eval_neg_op with finite input must return F64"
    );
    let Ok(SlotValue::F64(f)) = result else {
        return;
    };
    assert!(
        f.get().is_finite(),
        "eval_neg_op of a finite f64 must produce finite f64"
    );
}
