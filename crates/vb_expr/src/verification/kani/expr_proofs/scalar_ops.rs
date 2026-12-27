use crate::ExprError;
use crate::eval::{BinaryOp, UnaryOp, eval_binary_op, eval_unary_op};
use vb_core::SlotValue::{self, Bool, I64};

#[kani::proof]
fn verify_eval_binary_op_and_never_panics() {
    let left: SlotValue = kani::any();
    let right: SlotValue = kani::any();
    let result = eval_binary_op(BinaryOp::And, left, right);
    if let (Bool(x), Bool(y)) = (left, right) {
        assert!(matches!(result, Ok(Bool(b)) if b == (x && y)));
    }
}

#[kani::proof]
fn verify_eval_binary_op_or_never_panics() {
    let left: SlotValue = kani::any();
    let right: SlotValue = kani::any();
    let result = eval_binary_op(BinaryOp::Or, left, right);
    if let (Bool(x), Bool(y)) = (left, right) {
        assert!(matches!(result, Ok(Bool(b)) if b == (x || y)));
    }
}

#[kani::proof]
// FiniteF64::new only produces NonFiniteNumber. The other CoreError
// variants with collection drop loops are unreachable for scalar arithmetic.
#[kani::unwind(1)]
fn verify_eval_binary_op_add_never_panics() {
    let left: SlotValue = kani::any();
    let right: SlotValue = kani::any();
    let result = eval_binary_op(BinaryOp::Add, left, right);
    if let (I64(x), I64(y)) = (left, right) {
        match x.checked_add(y) {
            Some(expected) => assert!(matches!(result, Ok(I64(z)) if z == expected)),
            None => assert!(matches!(result, Err(ExprError::IntegerOverflow))),
        }
    }
}

#[kani::proof]
// FiniteF64::new only produces NonFiniteNumber. The other CoreError
// variants with collection drop loops are unreachable for scalar arithmetic.
#[kani::unwind(1)]
fn verify_eval_binary_op_sub_never_panics() {
    let left: SlotValue = kani::any();
    let right: SlotValue = kani::any();
    let result = eval_binary_op(BinaryOp::Sub, left, right);
    if let (I64(x), I64(y)) = (left, right) {
        match x.checked_sub(y) {
            Some(expected) => assert!(matches!(result, Ok(I64(z)) if z == expected)),
            None => assert!(matches!(result, Err(ExprError::IntegerOverflow))),
        }
    }
}

#[kani::proof]
// FiniteF64::new only produces NonFiniteNumber. The other CoreError
// variants with collection drop loops are unreachable for scalar arithmetic.
#[kani::unwind(1)]
fn verify_eval_binary_op_mul_never_panics() {
    // The companion proof covers every other pair, including mixed promotion.
    let x: i64 = kani::any();
    let y: i64 = kani::any();
    let result = eval_binary_op(BinaryOp::Mul, I64(x), I64(y));
    match x.checked_mul(y) {
        Some(expected) => assert!(matches!(result, Ok(I64(z)) if z == expected)),
        None => assert!(matches!(result, Err(ExprError::IntegerOverflow))),
    }
}

// Keep non-integer pairs separate so IEEE arithmetic and integer overflow
// are solved independently. Only scalar errors are reachable (no vector drops).
#[kani::proof]
#[kani::unwind(1)]
fn verify_mul_remaining_operand_pairs() {
    let left: SlotValue = kani::any();
    let right: SlotValue = kani::any();
    if !matches!((left, right), (I64(_), I64(_))) {
        let result = eval_binary_op(BinaryOp::Mul, left, right);
        if matches!(left, I64(_) | SlotValue::F64(_)) && matches!(right, I64(_) | SlotValue::F64(_))
        {
            assert!(matches!(
                result,
                Ok(SlotValue::F64(_)) | Err(ExprError::NonFiniteFloat)
            ));
        } else {
            assert!(matches!(result, Err(ExprError::TypeMismatch { .. })));
        }
    }
}

#[kani::proof]
// FiniteF64::new only produces NonFiniteNumber. The other CoreError
// variants with collection drop loops are unreachable for scalar arithmetic.
#[kani::unwind(1)]
fn verify_eval_binary_op_div_never_panics() {
    // The companion proof covers every other pair, including mixed promotion.
    let x: i64 = kani::any();
    let y: i64 = kani::any();
    let result = eval_binary_op(BinaryOp::Div, I64(x), I64(y));
    match x.checked_div(y) {
        Some(expected) => assert!(matches!(result, Ok(I64(z)) if z == expected)),
        None if y == 0 => assert!(matches!(result, Err(ExprError::DivisionByZero))),
        None => assert!(matches!(result, Err(ExprError::IntegerOverflow))),
    }
}

// Keep non-integer pairs separate so IEEE arithmetic and integer overflow
// are solved independently. Only scalar errors are reachable (no vector drops).
#[kani::proof]
#[kani::unwind(1)]
fn verify_div_remaining_operand_pairs() {
    let left: SlotValue = kani::any();
    let right: SlotValue = kani::any();
    // Kani 0.69 flags the intermediate NaN of floating zero / zero
    // before production can map it to NonFiniteFloat. zero_division_operand_matrix
    // covers every such pair explicitly. The integer proof covers all I64 pairs.
    let zero = |operand| match operand {
        I64(x) => x == 0,
        SlotValue::F64(x) => x.get() == 0.0,
        _ => false,
    };
    if !(matches!((left, right), (I64(_), I64(_))) || (zero(left) && zero(right))) {
        let result = eval_binary_op(BinaryOp::Div, left, right);
        if matches!(left, I64(_) | SlotValue::F64(_)) && matches!(right, I64(_) | SlotValue::F64(_))
        {
            assert!(matches!(
                result,
                Ok(SlotValue::F64(_)) | Err(ExprError::NonFiniteFloat)
            ));
        } else {
            assert!(matches!(result, Err(ExprError::TypeMismatch { .. })));
        }
    }
}

#[kani::proof]
fn verify_eval_unary_op_not_never_panics() {
    let value: SlotValue = kani::any();
    let result = eval_unary_op(UnaryOp::Not, value);
    if let Bool(x) = value {
        assert!(matches!(result, Ok(Bool(y)) if y != x));
    }
}

#[kani::proof]
// FiniteF64::new only produces NonFiniteNumber. The other CoreError
// variants with collection drop loops are unreachable for scalar arithmetic.
#[kani::unwind(1)]
fn verify_eval_unary_op_neg_never_panics() {
    let value: SlotValue = kani::any();
    let result = eval_unary_op(UnaryOp::Neg, value);
    if let I64(x) = value {
        match x.checked_neg() {
            Some(expected) => assert!(matches!(result, Ok(I64(y)) if y == expected)),
            None => assert!(matches!(result, Err(ExprError::IntegerOverflow))),
        }
    }
}

#[kani::proof]
fn verify_eval_binary_op_eq_never_panics() {
    let left: SlotValue = kani::any();
    let right: SlotValue = kani::any();
    let result = eval_binary_op(BinaryOp::Eq, left, right);
    assert!(matches!(result, Ok(Bool(b)) if b == (left == right)));
}

#[kani::proof]
fn verify_eval_binary_op_cmp_never_panics() {
    let left: SlotValue = kani::any();
    let right: SlotValue = kani::any();
    let result = eval_binary_op(BinaryOp::Lt, left, right);
    if let (I64(x), I64(y)) = (left, right) {
        assert!(matches!(result, Ok(Bool(b)) if b == (x < y)));
    }
    let result = eval_binary_op(BinaryOp::Lte, left, right);
    if let (I64(x), I64(y)) = (left, right) {
        assert!(matches!(result, Ok(Bool(b)) if b == (x <= y)));
    }
    let result = eval_binary_op(BinaryOp::Gt, left, right);
    if let (I64(x), I64(y)) = (left, right) {
        assert!(matches!(result, Ok(Bool(b)) if b == (x > y)));
    }
    let result = eval_binary_op(BinaryOp::Gte, left, right);
    if let (I64(x), I64(y)) = (left, right) {
        assert!(matches!(result, Ok(Bool(b)) if b == (x >= y)));
    }
}
