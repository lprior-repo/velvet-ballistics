//! Reference Models for velvet-ballistics.
//!
//! These are slow, obvious, allocation-friendly reference implementations.
//! They serve as the golden reference for differential testing.

#![forbid(unsafe_code)]

pub mod engine_model;
pub mod replay_model;
pub mod resource_model;
pub mod step_state_model;
pub mod taint_model;

#[cfg(test)]
mod engine_vs_reference_tests;
#[cfg(test)]
mod taint_vs_reference_tests;
