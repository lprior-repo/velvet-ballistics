#![forbid(unsafe_code)]

use crate::engine::expr_eval::stack::{ExprStack, pop_value, push_value, pushed_depth};
use crate::errors::EngineError;
use crate::limits::MAX_EXPRESSION_STACK_USIZE;
use crate::value::SlotValue;

#[kani::proof]
#[kani::unwind(4)]
fn harness_new_valid_capacity() {
    let capacity: u8 = kani::any();
    kani::assume(usize::from(capacity) <= MAX_EXPRESSION_STACK_USIZE);

    let result = ExprStack::new(capacity);
    assert!(result.is_ok());

    let Ok(stack) = result else {
        panic!("valid stack operation failed")
    };
    assert_eq!(stack.len(), 0);
}

#[kani::proof]
#[kani::unwind(4)]
fn harness_new_invalid_capacity() {
    let capacity: u8 = kani::any();
    kani::assume(usize::from(capacity) > MAX_EXPRESSION_STACK_USIZE);

    let result = ExprStack::new(capacity);
    assert!(result.is_err());

    match result {
        Err(EngineError::ExpressionStackOverflow { max }) => {
            assert_eq!(max, capacity);
        }
        _ => unreachable!(),
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn harness_push_with_room() {
    let capacity: u8 = kani::any();
    kani::assume(usize::from(capacity) <= MAX_EXPRESSION_STACK_USIZE);
    kani::assume(capacity > 0);

    let Ok(mut stack) = ExprStack::new(capacity) else {
        panic!("valid stack operation failed")
    };

    let result = stack.push(SlotValue::Null);
    assert!(result.is_ok());
    assert_eq!(stack.len(), 1);
}

#[kani::proof]
#[kani::unwind(4)]
fn harness_push_overflow_returns_error() {
    let Ok(mut stack) = ExprStack::new(1) else {
        panic!("valid stack operation failed")
    };
    assert!(stack.push(SlotValue::Null).is_ok());
    assert_eq!(stack.len(), 1);

    let result = stack.push(SlotValue::Null);
    assert!(result.is_err());

    match result {
        Err(EngineError::ExpressionStackOverflow { max }) => {
            assert_eq!(max, 1);
        }
        _ => unreachable!("expected overflow error"),
    }
}

#[kani::proof]
// pop_tainted eagerly compares a 44-byte invariant label plus loop exit.
#[kani::unwind(45)]
fn harness_pop_with_items() {
    // All nonempty lengths of the four-slot fixture.
    let initial_len = 1 + kani::any::<u8>() % 4;

    let Ok(mut stack) = ExprStack::new(4) else {
        panic!("valid stack operation failed")
    };
    for _ in 0..initial_len {
        assert!(stack.push(SlotValue::Null).is_ok());
    }

    let result = stack.pop();
    assert!(result.is_ok());
    assert_eq!(stack.len(), initial_len - 1);
}

#[kani::proof]
#[kani::unwind(4)]
fn harness_pop_empty_returns_underflow() {
    let Ok(stack) = ExprStack::new(4) else {
        panic!("valid stack operation failed")
    };
    assert_eq!(stack.len(), 0);
    let mut stack = stack;

    let result = stack.pop();
    assert!(result.is_err());

    match result {
        Err(EngineError::ExpressionStackUnderflow) => {}
        _ => unreachable!("expected underflow error"),
    }
}

#[kani::proof]
// pop_tainted eagerly compares a 44-byte invariant label plus loop exit.
#[kani::unwind(45)]
fn harness_push_pop_roundtrip() {
    let capacity: u8 = kani::any();
    kani::assume(usize::from(capacity) <= MAX_EXPRESSION_STACK_USIZE);
    kani::assume(capacity > 0);

    // Borrow each result so the proof checks production values, without
    // traversing the destructor graph of unrelated EngineError variants.
    let mut constructed = ExprStack::new(capacity);
    assert!(constructed.is_ok());
    if let Ok(stack) = &mut constructed {
        let pushed = push_value(stack, SlotValue::Null);
        assert!(pushed.is_ok());
        let popped = pop_value(stack);
        assert!(matches!(&popped, Ok(SlotValue::Null)));
        std::mem::forget((pushed, popped));
    }
    std::mem::forget(constructed);
}

#[kani::proof]
// pop_tainted eagerly compares a 44-byte invariant label plus loop exit.
#[kani::unwind(45)]
fn harness_pop_pair_underflow() {
    let Ok(mut stack) = ExprStack::new(4) else {
        panic!("valid stack operation failed")
    };
    assert!(stack.push(SlotValue::I64(42)).is_ok());
    assert_eq!(stack.len(), 1);

    let result = pop_value(&mut stack);
    assert!(result.is_ok());
    assert_eq!(stack.len(), 0);

    let result2 = pop_value(&mut stack);
    assert!(result2.is_err());
    match result2 {
        Err(EngineError::ExpressionStackUnderflow) => {}
        _ => unreachable!("expected underflow"),
    }
}

#[kani::proof]
// All valid positive capacities, plus the loop exit at the 64-slot limit.
#[kani::unwind(65)]
fn harness_push_to_capacity_then_overflow() {
    let capacity: u8 = kani::any();
    kani::assume(usize::from(capacity) <= MAX_EXPRESSION_STACK_USIZE);
    kani::assume(capacity > 0);

    let Ok(mut depth) = crate::engine::expr_eval::stack::initial_depth(capacity) else {
        panic!("valid stack operation failed")
    };
    for n in 1..=capacity {
        let result = pushed_depth(depth, capacity);
        assert!(result.is_ok());
        assert_eq!(result, Ok(n));
        if let Ok(next) = result {
            depth = next;
        }
    }
    let result = pushed_depth(depth, capacity);
    assert!(result.is_err());
}
