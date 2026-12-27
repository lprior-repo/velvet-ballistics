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
    let left: SlotValue = kani::any();
    let right: SlotValue = kani::any();
    let result = eval_binary_op(BinaryOp::Mul, left, right);
    if let (I64(x), I64(y)) = (left, right) {
        match x.checked_mul(y) {
            Some(expected) => assert!(matches!(result, Ok(I64(z)) if z == expected)),
            None => assert!(matches!(result, Err(ExprError::IntegerOverflow))),
        }
    }
}

#[kani::proof]
// FiniteF64::new only produces NonFiniteNumber. The other CoreError
// variants with collection drop loops are unreachable for scalar arithmetic.
#[kani::unwind(1)]
fn verify_eval_binary_op_div_never_panics() {
    let left: SlotValue = kani::any();
    let right: SlotValue = kani::any();
    let result = eval_binary_op(BinaryOp::Div, left, right);
    if let (I64(x), I64(y)) = (left, right) {
        match x.checked_div(y) {
            Some(expected) => assert!(matches!(result, Ok(I64(z)) if z == expected)),
            None if y == 0 => assert!(matches!(result, Err(ExprError::DivisionByZero))),
            None => assert!(matches!(result, Err(ExprError::IntegerOverflow))),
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
