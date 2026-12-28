#![forbid(unsafe_code)]

use crate::engine::signals::StepBudget;
use crate::limits::MAX_STEP_BUDGET;
use crate::value::{Taint, join_taint};

#[kani::proof]
#[kani::unwind(12)]
fn vbjpq733_step_budget_try_take_no_panic() {
    let value: u64 = kani::any();
    let mut budget = StepBudget::new(value);
    let _ = budget.try_take();
    kani::assert(
        budget.remaining() <= MAX_STEP_BUDGET,
        "remaining bounded after try_take",
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_step_budget_remaining_bounded() {
    let value: u64 = kani::any();
    let budget = StepBudget::new(value);
    kani::assert(
        budget.remaining() <= MAX_STEP_BUDGET,
        "remaining <= MAX after production new",
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_step_budget_zero_returns_false() {
    let mut budget = StepBudget::new(0);
    kani::assert(budget.remaining() == 0, "zero budget has 0 remaining");
    match budget.try_take() {
        Ok(false) => {}
        Ok(true) => kani::assert(false, "zero budget must NOT return Ok(true)"),
        Err(_) => kani::assert(false, "zero budget must NOT error"),
    }
}

#[kani::proof]
#[kani::unwind(12)]
fn vbjpq733_step_budget_positive_decrements() {
    let value: u64 = kani::any();
    kani::assume(value > 0 && value <= MAX_STEP_BUDGET);
    let mut budget = StepBudget::new(value);
    let before = budget.remaining();
    kani::assume(before > 0);
    match budget.try_take() {
        Ok(true) => kani::assert(budget.remaining() == before - 1, "must decrement by 1"),
        Ok(false) => kani::assert(false, "positive budget must return Ok(true) on first take"),
        Err(_) => kani::assert(false, "valid budget must not error"),
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_step_budget_new_clamp_above_max() {
    let value: u64 = kani::any();
    kani::assume(value > MAX_STEP_BUDGET);
    let budget = StepBudget::new(value);
    kani::assert(
        budget.remaining() == MAX_STEP_BUDGET,
        "value > MAX must clamp to MAX",
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_step_budget_new_pass_through() {
    let value: u64 = kani::any();
    kani::assume(value <= MAX_STEP_BUDGET);
    let budget = StepBudget::new(value);
    kani::assert(
        budget.remaining() == value,
        "value <= MAX passes through unchanged",
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_step_budget_new_clamp_idempotent() {
    let value: u64 = kani::any();
    let once = StepBudget::new(value);
    let twice = StepBudget::new(once.remaining());
    kani::assert(
        once.remaining() == twice.remaining(),
        "production clamp must be idempotent",
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_step_budget_max_equals_constant() {
    kani::assert(
        StepBudget::MAX.remaining() == MAX_STEP_BUDGET,
        "MAX.remaining() == MAX_STEP_BUDGET",
    );
}

fn taint_discriminant(t: Taint) -> u8 {
    match t {
        Taint::Clean => 0,
        Taint::Random => 1,
        Taint::TimeDependent => 2,
        Taint::DerivedFromSecret => 3,
        Taint::Secret => 4,
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_join_taint_commutative() {
    let a: Taint = kani::any();
    let b: Taint = kani::any();
    kani::assert(
        join_taint(a, b) == join_taint(b, a),
        "join_taint must be commutative",
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_join_taint_associative() {
    let a: Taint = kani::any();
    let b: Taint = kani::any();
    let c: Taint = kani::any();
    kani::assert(
        join_taint(join_taint(a, b), c) == join_taint(a, join_taint(b, c)),
        "join_taint must be associative",
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_join_taint_idempotent() {
    let a: Taint = kani::any();
    kani::assert(join_taint(a, a) == a, "join_taint must be idempotent");
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_join_taint_clean_identity() {
    let a: Taint = kani::any();
    kani::assert(
        join_taint(a, Taint::Clean) == a,
        "Clean must be right identity",
    );
    kani::assert(
        join_taint(Taint::Clean, a) == a,
        "Clean must be left identity",
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_join_taint_monotonic() {
    let a: Taint = kani::any();
    let b: Taint = kani::any();
    let result = join_taint(a, b);
    let discs = [
        taint_discriminant(a),
        taint_discriminant(b),
        taint_discriminant(result),
    ];
    kani::assert(discs[2] >= discs[0], "result disc >= a disc");
    kani::assert(discs[2] >= discs[1], "result disc >= b disc");
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_join_taint_random_secret() {
    kani::assert(
        join_taint(Taint::Random, Taint::Secret) == Taint::Secret,
        "a random value joined with a secret is a secret",
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn vbjpq733_join_taint_secret_top() {
    let a: Taint = kani::any();
    kani::assert(
        join_taint(a, Taint::Secret) == Taint::Secret,
        "Secret absorbs all",
    );
}
