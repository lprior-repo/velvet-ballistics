//! Quality invariant gate: contract validation, scan routing, and nextest-backed behavioral checks.

mod bindings;
mod runner;
mod scans;

pub(crate) use runner::run;
