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

// production `StepBudget` (crates/vb_core/src/engine/signals.rs:7-10) with one minimal
// production `StepBudget` at crates/vb_core/src/engine/signals.rs:7-10). The mirror struct
#[verifier::external_type_specification]
pub struct ExStepBudget(production::StepBudget);

// (production at `crates/vb_core/src/limits.rs:43 = 10_000`).
#[allow(non_upper_case_globals)]
pub const SPEC_MAX_STEP_BUDGET: u64 = 10_000;

pub open spec fn max_step_budget() -> int {
    SPEC_MAX_STEP_BUDGET as int
}

pub open spec fn spec_step_budget_invariant(remaining: int) -> bool {
    0 <= remaining && remaining <= max_step_budget()
}

pub open spec fn spec_new(v: int) -> int {
    if v > max_step_budget() {
        max_step_budget()
    } else {
        v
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

pub proof fn proof_remaining_bounded(initial: int)
    requires
        initial >= 0,
    ensures
        spec_step_budget_invariant(spec_new(initial)),
{
    let clamped = spec_new(initial);
    assert(spec_step_budget_invariant(clamped));
}

pub proof fn proof_try_take_preserves_invariant(remaining: int)
    requires
        spec_step_budget_invariant(remaining),
    ensures
        spec_step_budget_invariant(spec_try_take(remaining).1),
{
    let (took, new_rem) = spec_try_take(remaining);
    if remaining > 0 && remaining <= max_step_budget() {
        assert(new_rem == remaining - 1);
        assert(new_rem >= 0);
        assert(new_rem <= max_step_budget());
    } else if remaining == 0 {
        assert(new_rem == 0);
        assert(spec_step_budget_invariant(new_rem));
    } else {
        assert(false);
    }
}

pub proof fn proof_max_budget_valid()
    ensures
        spec_step_budget_invariant(max_step_budget()),
{
    assert(spec_step_budget_invariant(max_step_budget()));
}

pub proof fn proof_zero_budget_valid()
    ensures
        spec_step_budget_invariant(0),
{
    assert(spec_step_budget_invariant(0));
}

pub proof fn proof_boundary_values()
    ensures
        spec_step_budget_invariant(0),
        spec_step_budget_invariant(max_step_budget()),
{
    assert(spec_step_budget_invariant(0));
    assert(spec_step_budget_invariant(max_step_budget()));
}

pub proof fn proof_try_take_success_condition(remaining: int)
    requires
        spec_step_budget_invariant(remaining),
    ensures
        spec_try_take(remaining).0 == (remaining > 0),
{
    let (ok, _) = spec_try_take(remaining);
    if remaining > 0 {
        assert(ok == true);
    } else {
        assert(ok == false);
    }
}

pub proof fn proof_try_take_true_decreases(remaining: int)
    requires
        remaining > 0,
        spec_step_budget_invariant(remaining),
    ensures
        spec_try_take(remaining).1 == remaining - 1,
{
    let (_, new_rem) = spec_try_take(remaining);
    assert(new_rem == remaining - 1);
}

pub proof fn proof_try_take_false_unchanged(remaining: int)
    requires
        remaining == 0,
    ensures
        spec_try_take(remaining).1 == remaining,
{
    let (_, new_rem) = spec_try_take(remaining);
    assert(new_rem == remaining);
}

pub proof fn proof_try_take_never_increases(remaining: int)
    requires
        spec_step_budget_invariant(remaining),
    ensures
        spec_try_take(remaining).1 <= remaining,
{
    let (_, new_rem) = spec_try_take(remaining);
    if remaining > 0 && remaining <= max_step_budget() {
        assert(new_rem == remaining - 1);
        assert(new_rem <= remaining);
    } else if remaining == 0 {
        assert(new_rem == 0);
        assert(new_rem <= remaining);
    } else {
        assert(false);
    }
}

pub fn exec_proof_step_budget_new_clamps(value: u64) -> (budget: production::StepBudget)
    ensures
        budget.remaining as int == spec_new(value as int),
        spec_step_budget_invariant(budget.remaining as int),
{
    let budget = production::StepBudget::new(value);
    budget
}

pub fn exec_proof_step_budget_try_take(initial: u64) -> (budget: production::StepBudget)
    ensures
        budget.remaining as int <= spec_new(initial as int),
        spec_step_budget_invariant(budget.remaining as int),
{
    let mut budget = production::StepBudget::new(initial);
    let _ = budget.try_take();
    budget
}

fn main() {
}

}
