//   - `StepBudget`             <- crates/vb_core/src/engine/signals.rs:8-10
//   - `EngineSignal`           <- crates/vb_core/src/engine/signals.rs:67-75
//   - `StepBudget::new`        <- crates/vb_core/src/engine/signals.rs:18-26
//   - `StepBudget::try_take`   <- crates/vb_core/src/engine/signals.rs:28-38
//   - `StepBudget::remaining`  <- crates/vb_core/src/engine/signals.rs:41-43
//   - `StepBudget::from_env`   <- crates/vb_core/src/engine/signals.rs:49-62
//   - `StepBudget::MAX`        <- crates/vb_core/src/engine/signals.rs:13-15
//   - `mark_step_after_signal` <- crates/vb_core/src/engine/step.rs:96-108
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
