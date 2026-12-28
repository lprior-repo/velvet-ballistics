#![forbid(unsafe_code)]

use crate::engine::expr_eval::ops::eval_expr_operator;
use crate::engine::expr_eval::stack::ExprStack;
use crate::errors::EngineError;
use crate::limits::MAX_EXPRESSION_STACK;
use crate::value::SlotValue;
use crate::value_store::ValueStore;
use crate::workflow::ExprOp;

fn operands(left: i64, right: i64) -> ExprStack {
    let Ok(mut stack) = ExprStack::new(MAX_EXPRESSION_STACK) else {
        panic!("valid stack capacity rejected")
    };
    assert!(stack.push(SlotValue::I64(left)).is_ok());
    assert!(stack.push(SlotValue::I64(right)).is_ok());
    stack
}

#[kani::proof]
// Kani #5101. Division never iterates the store. Fixed seeds prove no iteration order.
#[kani::stub(std::hash::RandomState::new, kani_support::fixed_random_state)]
// pop_tainted eagerly compares a 44-byte invariant label plus loop exit.
#[kani::unwind(45)]
fn kani_div_by_zero_returns_error() {
    let mut stack = operands(kani::any(), 0);
    let mut store = ValueStore::new();
    let result = eval_expr_operator(ExprOp::Div, &mut stack, &mut store);

    assert!(result.is_err());
    assert!(matches!(result, Err(EngineError::DivisionByZero)));
}

#[kani::proof]
// Kani #5101. Division never iterates the store. Fixed seeds prove no iteration order.
#[kani::stub(std::hash::RandomState::new, kani_support::fixed_random_state)]
// pop_tainted eagerly compares a 44-byte invariant label plus loop exit.
#[kani::unwind(45)]
fn kani_div_by_nonzero_succeeds() {
    let left: i64 = kani::any();
    let right: i64 = kani::any();
    // numeric::div maps zero and MIN / -1 to the errors checked in the other two proofs.
    let Some(quotient) = left.checked_div(right) else {
        return;
    };
    // eval_div pops two operands, then uses this production decision
    // for both error disposition and the exact value pushed back.
    let result = crate::numeric::div(SlotValue::I64(left), SlotValue::I64(right));
    assert!(result.is_ok());
    assert_eq!(result, Ok(SlotValue::I64(quotient)));
}

#[kani::proof]
// Kani #5101. Division never iterates the store. Fixed seeds prove no iteration order.
#[kani::stub(std::hash::RandomState::new, kani_support::fixed_random_state)]
// pop_tainted eagerly compares a 44-byte invariant label plus loop exit.
#[kani::unwind(45)]
fn kani_div_i64_min_neg_one() {
    let mut stack = operands(i64::MIN, -1);
    let mut store = ValueStore::new();
    let result = eval_expr_operator(ExprOp::Div, &mut stack, &mut store);

    assert!(result.is_err());
    assert!(matches!(
        result,
        Err(EngineError::InvalidCompiledWorkflow { .. })
    ));
}
