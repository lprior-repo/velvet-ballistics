//! Deterministic simulation and a simple reference interpreter.
//!
//! The interpreter in this module executes the shared syntax tree.  It is the
//! specification-facing reference required by "Simulation", not the allocated,
//! numeric-table engine required for production by "Engine requirements".

mod host;
mod machine;
mod runtime;

pub use host::{Grant, Host, HostError, ScriptHost, WaitFor};
pub use machine::{Interpreter, StartError};
pub use runtime::{
    Admission, Config, EffectKind, Event, Fault, History, Identity, Observation, Outcome, Pending,
    PendingKind, Problem, Record, Refusal, Request, RequestIdentity, Role, RunResult, SettleAnswer,
    StateEnding, StateRecord, Status,
};

/// A deterministic source of time and randomness, with an optional event script.
///
/// `ScriptHost` never reads the system clock.  With `automatic_time` enabled and
/// no scripted event left, it advances to the next wake or attempt deadline.
#[must_use]
pub fn scripted(seed: u64) -> ScriptHost {
    ScriptHost::new(seed)
}
