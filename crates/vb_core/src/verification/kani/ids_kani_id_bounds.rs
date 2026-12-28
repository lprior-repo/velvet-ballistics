#![forbid(unsafe_code)]

use super::*;

#[kani::proof]
fn step_idx_as_usize_never_panics() {
    let a: u16 = kani::any();
    let b: u16 = kani::any();
    let left = StepIdx::new(a).as_usize();
    let right = StepIdx::new(b).as_usize();
    assert_eq!(left.cmp(&right), a.cmp(&b));
}

#[kani::proof]
fn slot_idx_as_usize_never_panics() {
    let a: u16 = kani::any();
    let b: u16 = kani::any();
    let left = SlotIdx::new(a).as_usize();
    let right = SlotIdx::new(b).as_usize();
    assert_eq!(left.cmp(&right), a.cmp(&b));
}

#[kani::proof]
fn expr_idx_as_usize_never_panics() {
    let a: u16 = kani::any();
    let b: u16 = kani::any();
    let left = ExprIdx::new(a).as_usize();
    let right = ExprIdx::new(b).as_usize();
    assert_eq!(left.cmp(&right), a.cmp(&b));
}

#[kani::proof]
fn accessor_idx_as_usize_never_panics() {
    let a: u16 = kani::any();
    let b: u16 = kani::any();
    let left = AccessorIdx::new(a).as_usize();
    let right = AccessorIdx::new(b).as_usize();
    assert_eq!(left.cmp(&right), a.cmp(&b));
}

#[kani::proof]
fn const_idx_as_usize_never_panics() {
    let a: u16 = kani::any();
    let b: u16 = kani::any();
    let left = ConstIdx::new(a).as_usize();
    let right = ConstIdx::new(b).as_usize();
    assert_eq!(left.cmp(&right), a.cmp(&b));
}

#[kani::proof]
fn fanout_limit_as_usize_never_panics() {
    let value: u32 = kani::any();
    let limit = FanoutLimit::new(value);
    assert_eq!(
        limit.as_usize() as u128,
        u128::from(value).min(usize::MAX as u128)
    );
}

#[kani::proof]
fn branch_idx_get_never_panics() {
    let value: u16 = kani::any();
    assert_eq!(BranchIdx::new(value).get(), value);
}

#[kani::proof]
fn step_idx_as_usize_returns_usize_from_u16() {
    let inner = kani::any::<u16>();
    let id = StepIdx::new(inner);
    let result = id.as_usize();
    kani::assert(
        result == usize::from(inner),
        "as_usize must equal usize::from(inner)",
    );
}

#[kani::proof]
fn slot_idx_as_usize_returns_usize_from_u16() {
    let inner = kani::any::<u16>();
    let id = SlotIdx::new(inner);
    let result = id.as_usize();
    kani::assert(
        result == usize::from(inner),
        "as_usize must equal usize::from(inner)",
    );
}

#[kani::proof]
fn expr_idx_as_usize_returns_usize_from_u16() {
    let inner = kani::any::<u16>();
    let id = ExprIdx::new(inner);
    let result = id.as_usize();
    kani::assert(
        result == usize::from(inner),
        "as_usize must equal usize::from(inner)",
    );
}

#[kani::proof]
fn accessor_idx_as_usize_returns_usize_from_u16() {
    let inner = kani::any::<u16>();
    let id = AccessorIdx::new(inner);
    let result = id.as_usize();
    kani::assert(
        result == usize::from(inner),
        "as_usize must equal usize::from(inner)",
    );
}

#[kani::proof]
fn const_idx_as_usize_returns_usize_from_u16() {
    let inner = kani::any::<u16>();
    let id = ConstIdx::new(inner);
    let result = id.as_usize();
    kani::assert(
        result == usize::from(inner),
        "as_usize must equal usize::from(inner)",
    );
}
