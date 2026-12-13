//   - production::StepBudget::new       <- crates/vb_core/src/engine/signals.rs:18-26
//   - production::StepBudget::try_take  <- crates/vb_core/src/engine/signals.rs:28-38
//   - production::StepBudget::remaining <- crates/vb_core/src/engine/signals.rs:41-43
//   - production::StepBudget::MAX       <- crates/vb_core/src/engine/signals.rs:13-15
//   - production::EngineError::StepCounterOverflow <- crates/vb_core/src/errors.rs:302
#[path = "extern_signals_invariant.rs"]
mod production;

pub use production::{EngineError, EngineSignal, StepBudget};

use vstd::prelude::*;

verus! {

// `crates/vb_core/src/engine/signals.rs:8-10` is declared OUTSIDE
#[verifier::external_type_specification]
pub struct ExStepBudget(production::StepBudget);

// (production at `crates/vb_core/src/limits.rs:43 = 10_000`).
#[allow(non_upper_case_globals)]
pub const SPEC_MAX_STEP_BUDGET: u64 = 10_000;

pub open spec fn max_step_budget() -> int {
    SPEC_MAX_STEP_BUDGET as int
}

pub open spec fn spec_remaining_bounded(remaining: int) -> bool {
    0 <= remaining && remaining <= max_step_budget()
}

pub open spec fn spec_step_budget_invariant(remaining: int) -> bool {
    spec_remaining_bounded(remaining)
}

pub open spec fn spec_new(value: int) -> int {
    if value > max_step_budget() {
        max_step_budget()
    } else {
        value
    }
}

pub open spec fn spec_try_take(remaining: int) -> (bool, int) {
    if remaining > 0 && remaining <= max_step_budget() {
        (true, remaining - 1)
    } else if remaining == 0 {
        (false, 0)
    } else {
        (false, remaining)
    }
}

// `crates/vb_core/src/engine/signals.rs:18-26`.
pub assume_specification[ production::StepBudget::new ](value: u64) -> (budget:
    production::StepBudget)
    ensures
        budget.remaining as int == spec_new(value as int),
        spec_step_budget_invariant(budget.remaining as int),
;

// `crates/vb_core/src/engine/signals.rs:28-38`:
pub assume_specification[ production::StepBudget::try_take ](
    budget: &mut production::StepBudget,
) -> (r: Result<bool, production::EngineError>)
    requires
        spec_step_budget_invariant(old(budget).remaining as int),
    ensures
        match r {
            Ok(true) => old(budget).remaining as int > 0 && final(budget).remaining as int == old(
                budget,
            ).remaining as int - 1,
            Ok(false) => old(budget).remaining as int == 0 && final(budget).remaining as int == old(
                budget,
            ).remaining as int,
            Err(_) => old(budget).remaining as int > max_step_budget()
                && final(budget).remaining as int == old(budget).remaining as int,
        },
        spec_step_budget_invariant(final(budget).remaining as int),
;

// `crates/vb_core/src/engine/signals.rs:41-43`.
pub assume_specification[ production::StepBudget::remaining ](
    budget: &production::StepBudget,
) -> (r: u64)
    ensures
        r as int == budget.remaining as int,
;

pub proof fn proof_try_take_monotonic(remaining: int)
    requires
        spec_remaining_bounded(remaining),
    ensures
        spec_try_take(remaining).1 <= remaining,
{
    if remaining == 0 {
        assert(spec_try_take(remaining) == (false, 0int));
        assert(spec_try_take(remaining).1 == 0 <= remaining);
    } else {
        assert(remaining > 0 && remaining <= max_step_budget());
        assert(spec_try_take(remaining) == (true, remaining - 1));
        assert(remaining - 1 <= remaining);
    }
}

pub proof fn proof_try_take_never_negative(remaining: int)
    requires
        spec_remaining_bounded(remaining),
    ensures
        spec_try_take(remaining).1 >= 0,
{
    if remaining == 0 {
        assert(spec_try_take(remaining) == (false, 0int));
        assert(spec_try_take(remaining).1 == 0 >= 0);
    } else {
        assert(remaining >= 1) by {
            assert(remaining > 0);
        };
        assert(remaining > 0 && remaining <= max_step_budget());
        assert(spec_try_take(remaining) == (true, remaining - 1));
        assert(remaining - 1 >= 0);
    }
}

pub proof fn proof_try_take_exact_decrement(remaining: int)
    requires
        remaining > 0,
        spec_remaining_bounded(remaining),
    ensures
        spec_try_take(remaining) == (true, remaining - 1),
{
    assert(remaining > 0 && remaining <= max_step_budget());
    assert(spec_try_take(remaining) == (true, remaining - 1));
}

pub proof fn proof_try_take_false_when_zero()
    ensures
        spec_try_take(0) == (false, 0int),
{
    assert(spec_try_take(0) == (false, 0int));
}

pub proof fn proof_try_take_preserves_invariant(remaining: int)
    requires
        spec_remaining_bounded(remaining),
    ensures
        spec_remaining_bounded(spec_try_take(remaining).1),
{
    if remaining == 0 {
        assert(spec_try_take(remaining) == (false, 0int));
        assert(spec_remaining_bounded(0int));
    } else {
        assert(remaining > 0 && remaining <= max_step_budget());
        assert(spec_try_take(remaining) == (true, remaining - 1));
        assert(remaining - 1 >= 0);
        assert(remaining - 1 <= max_step_budget());
    }
}

pub proof fn proof_new_clamps(value: int)
    requires
        value >= 0,
    ensures
        spec_remaining_bounded(spec_new(value)),
{
    if value > max_step_budget() {
        assert(spec_new(value) == max_step_budget());
        assert(spec_remaining_bounded(max_step_budget()));
    } else {
        assert(spec_new(value) == value);
        assert(spec_remaining_bounded(value));
    }
}

pub fn exec_proof_try_take_monotonic(initial: u64) -> (budget: production::StepBudget)
    requires
        spec_step_budget_invariant(initial as int),
    ensures
        budget.remaining as int <= initial as int,
        spec_step_budget_invariant(budget.remaining as int),
{
    let mut b = production::StepBudget::new(initial);
    let _ = b.try_take();
    b
}

pub fn exec_proof_try_take_never_negative(initial: u64) -> (budget: production::StepBudget)
    requires
        spec_step_budget_invariant(initial as int),
    ensures
        budget.remaining as int >= 0,
        spec_step_budget_invariant(budget.remaining as int),
{
    let mut b = production::StepBudget::new(initial);
    let _ = b.try_take();
    b
}

pub fn exec_proof_try_take_exact_decrement(initial: u64) -> (result: (bool, production::StepBudget))
    requires
        initial > 0,
        spec_step_budget_invariant(initial as int),
    ensures
        result.0 ==> (result.1.remaining as int == initial as int - 1),
        !result.0 ==> (result.1.remaining as int == initial as int),
        spec_step_budget_invariant(result.1.remaining as int),
{
    let mut b = production::StepBudget::new(initial);
    let r = b.try_take();
    let took = match r {
        Ok(v) => v,
        Err(_) => false,
    };
    (took, b)
}

pub fn exec_proof_try_take_zero_returns_false() -> (result: (bool, production::StepBudget))
    ensures
        result.0 == false,
        spec_step_budget_invariant(result.1.remaining as int),
{
    let mut b = production::StepBudget::new(0);
    let r = b.try_take();
    match r {
        Ok(true) => {
            assert(false);
        },
        Ok(false) => {},
        Err(_) => {
            assert(false);
        },
    }
    let took = match r {
        Ok(v) => v,
        Err(_) => { true },
    };
    (took, b)
}

pub fn exec_proof_new_clamps(value: u64) -> (budget: production::StepBudget)
    ensures
        budget.remaining as int == spec_new(value as int),
        spec_step_budget_invariant(budget.remaining as int),
{
    let budget = production::StepBudget::new(value);
    budget
}

fn main() {
}

}
