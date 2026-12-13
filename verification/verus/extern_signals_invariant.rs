//   - `StepBudget`                          <- crates/vb_core/src/engine/signals.rs:8-10
//   - `StepBudget::MAX`                     <- crates/vb_core/src/engine/signals.rs:13-15
//   - `StepBudget::new`                     <- crates/vb_core/src/engine/signals.rs:18-26
//   - `StepBudget::try_take`                <- crates/vb_core/src/engine/signals.rs:28-38
//   - `StepBudget::remaining`               <- crates/vb_core/src/engine/signals.rs:41-43
//   - `StepBudget::from_env`                <- crates/vb_core/src/engine/signals.rs:49-62
//   - `EngineError::StepCounterOverflow`    <- crates/vb_core/src/errors.rs:302
//   - `MAX_STEP_BUDGET = 10_000`            <- crates/vb_core/src/limits.rs:43
//   - `EngineSignal`                        <- crates/vb_core/src/engine/signals.rs:67-75
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

#[path = "production_inner/signals_production.rs"]
pub mod production_signals;

pub use production_signals::{EngineError, EngineSignal, StepBudget};
