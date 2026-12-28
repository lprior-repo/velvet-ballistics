#![forbid(unsafe_code)]

use crate::engine::expr_eval::stack::{ExprStack, popped_depth, pushed_depth};
use crate::limits::MAX_EXPRESSION_STACK_USIZE;

#[kani::proof]
// All four script operations plus the loop exit fit the existing bound.
#[kani::unwind(45)]
fn expr_stack_respects_capacity_under_symbolic_ops() {
    let capacity: u8 = kani::any();
    kani::assume(capacity >= 1);
    kani::assume(capacity <= 3);
    let mut depth = match crate::engine::expr_eval::stack::initial_depth(capacity) {
        Ok(stack) => stack,
        Err(_) => unreachable!("capacity within bound constructs"),
    };

    let script_len: u8 = kani::any();
    kani::assume(script_len <= 4);
    for _ in 0..script_len {
        let op: u8 = kani::any();
        match op % 2 {
            0 => {
                if let Ok(next) = pushed_depth(depth, capacity) {
                    depth = next;
                }
            }
            _ => {
                if let Some(next) = popped_depth(depth) {
                    depth = next;
                }
            }
        }
        kani::assert(
            usize::from(depth) <= usize::from(capacity),
            "stack length never exceeds capacity",
        );
    }
    kani::cover!(capacity == 1, "capacity-1 edge");
    kani::cover!(capacity == 3, "capacity-3 edge");
    kani::cover!(depth == capacity, "filled to capacity");
}

#[kani::proof]
#[kani::unwind(4)]
fn expr_stack_rejects_oversized_capacity() {
    let capacity: u8 = kani::any();
    let max = MAX_EXPRESSION_STACK_USIZE as u8;
    kani::assume(capacity > max);
    let result = ExprStack::new(capacity);
    kani::assert(result.is_err(), "oversized capacity rejected");
    kani::cover!(true, "oversized branch");
}

#[kani::proof]
#[kani::unwind(16)]
fn expr_stack_overflows_exactly_at_capacity() {
    let capacity: u8 = kani::any();
    kani::assume(capacity >= 1);
    kani::assume(capacity <= 3);
    let mut depth = match crate::engine::expr_eval::stack::initial_depth(capacity) {
        Ok(stack) => stack,
        Err(_) => unreachable!("capacity within bound constructs"),
    };

    for _ in 0..capacity {
        let result = pushed_depth(depth, capacity);
        kani::assert(result.is_ok(), "push within capacity succeeds");
        if let Ok(next) = result {
            depth = next;
        }
    }
    kani::assert(
        usize::from(depth) == usize::from(capacity),
        "stack filled exactly to capacity",
    );
    kani::assert(
        pushed_depth(depth, capacity).is_err(),
        "push past capacity overflows",
    );
    kani::cover!(capacity == 1, "overflow at capacity 1");
}
