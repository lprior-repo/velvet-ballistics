#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/step_state_machine_production.rs"]
pub mod step_state_machine_production;

pub use step_state_machine_production::{
    EngineSignal,
    SpecEngineError,
    SpecStepStateMirror,
    StepBudget,
    engine_signal_discriminant,
    spec_mark_step_after_signal,
    step_budget_from_env,
    step_budget_max,
    step_budget_new,
    step_budget_remaining,
    step_budget_try_take,
};

}
