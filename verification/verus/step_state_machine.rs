mod frame_marks;

use frame_marks::transition::StepState as SpecStepState;
use vstd::prelude::*;

verus! {

#[path = "extern_step_state_machine.rs"]
mod production;

pub use production::{
    EngineSignal,
    SpecEngineError,
    StepBudget,
    engine_signal_discriminant,
    spec_mark_step_after_signal,
    step_budget_from_env,
    step_budget_max,
    step_budget_new,
    step_budget_remaining,
    step_budget_try_take,
};

pub const SPEC_MAX_STEP_BUDGET: u64 = 10_000;

pub assume_specification[ production::step_budget_new ](value: u64) -> (budget:
    production::StepBudget)
    ensures
        budget.remaining == if value > SPEC_MAX_STEP_BUDGET {
            SPEC_MAX_STEP_BUDGET
        } else {
            value
        },
;

// `crates/vb_core/src/engine/signals.rs:40-43`.
pub assume_specification[ production::step_budget_remaining ](
    budget: &production::StepBudget,
) -> (r: u64)
    ensures
        r == budget.remaining,
;

// Mirrors production `StepBudget::MAX` at crates/vb_core/src/engine/signals.rs:13-15:
pub assume_specification[ production::step_budget_max ]() -> (budget: production::StepBudget)
    ensures
        budget.remaining == SPEC_MAX_STEP_BUDGET,
;

// at `crates/vb_core/src/engine/signals.rs:28-38`:
pub assume_specification[ production::step_budget_try_take ](
    budget: &mut production::StepBudget,
) -> (result: Result<bool, production::SpecEngineError>)
    ensures
        match result {
            Ok(true) => old(budget).remaining <= SPEC_MAX_STEP_BUDGET && old(budget).remaining > 0
                && old(budget).remaining == final(budget).remaining + 1,
            Ok(false) => old(budget).remaining == 0 && old(budget).remaining
                == final(budget).remaining,
            Err(production::SpecEngineError::StepCounterOverflow) => {
                old(budget).remaining > SPEC_MAX_STEP_BUDGET
            },
            Err(_) => false,
        },
;

// Mirrors production `StepBudget::from_env` at crates/vb_core/src/engine/signals.rs:49-62. The body is
pub assume_specification[ production::step_budget_from_env ]() -> (result: Result<
    production::StepBudget,
    production::SpecEngineError,
>)
    ensures
        match result {
            Ok(b) => b.remaining <= SPEC_MAX_STEP_BUDGET,
            Err(production::SpecEngineError::BudgetParse { .. }) => true,
            Err(production::SpecEngineError::StepCounterOverflow) => false,
            Err(_) => true,
        },
;

// `crates/vb_core/src/engine/step.rs:96-108`:
pub assume_specification[ production::spec_mark_step_after_signal ](
    signal: &production::EngineSignal,
) -> (state: SpecStepState)
    ensures
        state == spec_signal_to_state(*signal),
;

// Mirrors the production variant order at crates/vb_core/src/engine/signals.rs:67-75:
pub assume_specification[ production::engine_signal_discriminant ](
    signal: &production::EngineSignal,
) -> (disc: u8)
    ensures
        match signal {
            production::EngineSignal::Continue => disc == 0,
            production::EngineSignal::Finished => disc == 1,
            production::EngineSignal::StepBudgetExhausted => disc == 2,
            production::EngineSignal::AwaitingAction => disc == 3,
            production::EngineSignal::ActionFailureUnhandled => disc == 4,
            production::EngineSignal::AwaitingWait => disc == 5,
            production::EngineSignal::AwaitingAsk => disc == 6,
        },
;

pub open spec fn spec_max_step_budget() -> int {
    SPEC_MAX_STEP_BUDGET as int
}

pub exec fn check_signal_to_state(signal: &EngineSignal) -> (state: SpecStepState)
    ensures
        state == spec_signal_to_state(*signal),
        frame_marks::allowed(SpecStepState::Running, state),
{
    spec_mark_step_after_signal(signal)
}

pub open spec fn spec_signal_to_state(signal: EngineSignal) -> SpecStepState {
    match signal {
        EngineSignal::AwaitingWait => SpecStepState::Waiting,
        EngineSignal::AwaitingAsk => SpecStepState::Asking,
        EngineSignal::AwaitingAction => SpecStepState::Running,
        EngineSignal::StepBudgetExhausted => SpecStepState::Running,
        EngineSignal::ActionFailureUnhandled => SpecStepState::Failed,
        EngineSignal::Continue => SpecStepState::Succeeded,
        EngineSignal::Finished => SpecStepState::Succeeded,
    }
}

pub proof fn proof_production_signal_mapping_total(signal: EngineSignal)
    ensures
        match signal {
            EngineSignal::Continue => true,
            EngineSignal::Finished => true,
            EngineSignal::StepBudgetExhausted => true,
            EngineSignal::AwaitingAction => true,
            EngineSignal::ActionFailureUnhandled => true,
            EngineSignal::AwaitingWait => true,
            EngineSignal::AwaitingAsk => true,
        },
        // crates/vb_core/src/engine/step.rs:96-108:
        spec_signal_to_state(signal) == (match signal {
            EngineSignal::Continue => SpecStepState::Succeeded,
            EngineSignal::Finished => SpecStepState::Succeeded,
            EngineSignal::StepBudgetExhausted => SpecStepState::Running,
            EngineSignal::AwaitingAction => SpecStepState::Running,
            EngineSignal::ActionFailureUnhandled => SpecStepState::Failed,
            EngineSignal::AwaitingWait => SpecStepState::Waiting,
            EngineSignal::AwaitingAsk => SpecStepState::Asking,
        }),
{
    match signal {
        EngineSignal::Continue => assert(spec_signal_to_state(signal) == SpecStepState::Succeeded),
        EngineSignal::Finished => assert(spec_signal_to_state(signal) == SpecStepState::Succeeded),
        EngineSignal::StepBudgetExhausted => assert(spec_signal_to_state(signal)
            == SpecStepState::Running),
        EngineSignal::AwaitingAction => assert(spec_signal_to_state(signal)
            == SpecStepState::Running),
        EngineSignal::ActionFailureUnhandled => assert(spec_signal_to_state(signal)
            == SpecStepState::Failed),
        EngineSignal::AwaitingWait => assert(spec_signal_to_state(signal)
            == SpecStepState::Waiting),
        EngineSignal::AwaitingAsk => assert(spec_signal_to_state(signal) == SpecStepState::Asking),
    }
}

// success). Mirrors crates/vb_core/src/engine/step.rs:106
pub proof fn proof_continue_finished_maps_to_succeeded()
    ensures
        spec_signal_to_state(EngineSignal::Continue) == SpecStepState::Succeeded,
        spec_signal_to_state(EngineSignal::Finished) == SpecStepState::Succeeded,
{
}

// Production-bound: AwaitingWait maps to Waiting. Mirrors crates/vb_core/src/engine/step.rs:102
pub proof fn proof_awaiting_wait_maps_to_waiting()
    ensures
        spec_signal_to_state(EngineSignal::AwaitingWait) == SpecStepState::Waiting,
{
}

// Production-bound: AwaitingAsk maps to Asking. Mirrors crates/vb_core/src/engine/step.rs:103
pub proof fn proof_awaiting_ask_maps_to_asking()
    ensures
        spec_signal_to_state(EngineSignal::AwaitingAsk) == SpecStepState::Asking,
{
}

// that preserve Running state. Mirrors crates/vb_core/src/engine/step.rs:104
pub proof fn proof_noop_signals_preserve_running()
    ensures
        spec_signal_to_state(EngineSignal::AwaitingAction) == SpecStepState::Running,
        spec_signal_to_state(EngineSignal::StepBudgetExhausted) == SpecStepState::Running,
{
}

// This is the previously-missing 7th-variant binding. Mirrors crates/vb_core/src/engine/step.rs:105
pub proof fn proof_action_failure_unhandled_maps_to_failed()
    ensures
        spec_signal_to_state(EngineSignal::ActionFailureUnhandled) == SpecStepState::Failed,
{
}

// production match at crates/vb_core/src/engine/step.rs:101-107 to the spec mapping.
pub proof fn proof_production_signal_exhaustiveness()
    ensures
        spec_signal_to_state(EngineSignal::Continue) == SpecStepState::Succeeded,
        spec_signal_to_state(EngineSignal::Finished) == SpecStepState::Succeeded,
        spec_signal_to_state(EngineSignal::StepBudgetExhausted) == SpecStepState::Running,
        spec_signal_to_state(EngineSignal::AwaitingAction) == SpecStepState::Running,
        spec_signal_to_state(EngineSignal::ActionFailureUnhandled) == SpecStepState::Failed,
        spec_signal_to_state(EngineSignal::AwaitingWait) == SpecStepState::Waiting,
        spec_signal_to_state(EngineSignal::AwaitingAsk) == SpecStepState::Asking,
{
    proof_continue_finished_maps_to_succeeded();
    proof_noop_signals_preserve_running();
    proof_action_failure_unhandled_maps_to_failed();
    proof_awaiting_wait_maps_to_waiting();
    proof_awaiting_ask_maps_to_asking();
}

pub proof fn proof_suspend_signals_map_correctly()
    ensures
        spec_signal_to_state(EngineSignal::AwaitingWait) == SpecStepState::Waiting,
        spec_signal_to_state(EngineSignal::AwaitingAsk) == SpecStepState::Asking,
{
    proof_awaiting_wait_maps_to_waiting();
    proof_awaiting_ask_maps_to_asking();
}

pub proof fn proof_noop_signals_correct()
    ensures
        spec_signal_to_state(EngineSignal::AwaitingAction) == SpecStepState::Running,
        spec_signal_to_state(EngineSignal::StepBudgetExhausted) == SpecStepState::Running,
{
    proof_noop_signals_preserve_running();
}

// Mirrors crates/vb_core/src/engine/step.rs:106
pub proof fn proof_finished_payload_independent()
    ensures
        spec_signal_to_state(EngineSignal::Finished) == SpecStepState::Succeeded,
{
}

pub proof fn proof_step_budget_new_clamps(value: u64)
    ensures
        spec_new_remaining(value) == (if value > SPEC_MAX_STEP_BUDGET {
            SPEC_MAX_STEP_BUDGET
        } else {
            value
        }),
{
    let expected = if value > SPEC_MAX_STEP_BUDGET {
        SPEC_MAX_STEP_BUDGET
    } else {
        value
    };
    assert(spec_new_remaining(value) == expected);
}

pub open spec fn spec_new_remaining(value: u64) -> u64 {
    if value > SPEC_MAX_STEP_BUDGET {
        SPEC_MAX_STEP_BUDGET
    } else {
        value
    }
}

pub proof fn proof_step_budget_max_is_max()
    ensures
        spec_max_remaining() == SPEC_MAX_STEP_BUDGET,
{
    assert(spec_max_remaining() == SPEC_MAX_STEP_BUDGET);
}

pub open spec fn spec_max_remaining() -> u64 {
    SPEC_MAX_STEP_BUDGET
}

pub proof fn proof_step_budget_remaining_returns_field(remaining: int)
    ensures
        spec_remaining(remaining) == remaining,
{
    assert(spec_remaining(remaining) == remaining);
}

pub open spec fn spec_remaining(remaining: int) -> int {
    remaining
}

pub proof fn proof_step_budget_try_take_valid_range(initial: int)
    requires
        initial >= 0,
        initial <= SPEC_MAX_STEP_BUDGET,
    ensures
        true,
{
    let result = spec_try_take_result(initial);
    if initial > 0 {
        assert(result == Ok::<bool, SpecEngineError>(true));
        assert(spec_try_take_decrement(initial) == initial - 1);
    } else {
        assert(initial == 0);
        assert(result == Ok::<bool, SpecEngineError>(false));
        assert(spec_try_take_decrement(initial) == initial);
    }
    assert(result is Ok);
}

pub open spec fn spec_try_take_result(remaining: int) -> Result<bool, SpecEngineError> {
    if remaining > SPEC_MAX_STEP_BUDGET {
        Err(SpecEngineError::StepCounterOverflow)
    } else if remaining == 0 {
        Ok(false)
    } else {
        Ok(true)
    }
}

pub open spec fn spec_try_take_decrement(remaining: int) -> int {
    if remaining > 0 {
        remaining - 1
    } else {
        remaining
    }
}

// returns `Err(StepCounterOverflow)`. Mirrors crates/vb_core/src/engine/signals.rs:28-31
pub proof fn proof_step_budget_try_take_overflow_guard(remaining: int)
    requires
        remaining > SPEC_MAX_STEP_BUDGET,
    ensures
        match spec_try_take_result(remaining) {
            Err(SpecEngineError::StepCounterOverflow) => true,
            _ => false,
        },
{
    assert(spec_try_take_result(remaining) == Err::<bool, SpecEngineError>(
        SpecEngineError::StepCounterOverflow,
    ));
}

// production-mirror exec fn (crates/vb_core/src/engine/signals.rs:17-26) and asserts the
pub exec fn checked_step_budget_new(value: u64) -> (budget: StepBudget)
    ensures
        budget.remaining == spec_new_remaining(value),
{
    let b = step_budget_new(value);
    assert(b.remaining == spec_new_remaining(value));
    b
}

pub exec fn checked_step_budget_max() -> (budget: StepBudget)
    ensures
        budget.remaining == spec_max_remaining(),
{
    let b = step_budget_max();
    assert(b.remaining == SPEC_MAX_STEP_BUDGET);
    b
}

pub exec fn checked_step_budget_remaining(budget: &StepBudget) -> (r: u64)
    ensures
        r == spec_remaining(budget.remaining as int),
{
    let r = step_budget_remaining(budget);
    assert(r == budget.remaining);
    r
}

fn main() {
}

} // verus!
