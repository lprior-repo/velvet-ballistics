#![forbid(unsafe_code)]

pub(crate) mod body_entry;
mod branch_bounds;
pub mod collect;
pub mod for_each;
pub(crate) mod helpers;
mod iteration_bounds;
#[cfg(any(test, kani))]
mod iterator_reentry;
pub mod reduce;
pub mod repeat;
pub mod retry;
pub mod together;
pub mod wait_ask;

#[cfg(kani)]
pub mod reentry_proofs;

#[cfg(test)]
mod reentry_tests;

#[cfg(test)]
mod taint_iteration_tests;
