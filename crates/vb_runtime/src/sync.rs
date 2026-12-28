#![forbid(unsafe_code)]
//! The lock behind the queue and quota types. Loom builds swap it, so that the
//! models in `models::loom` explore the production types themselves.

#[cfg(all(loom, test))]
pub(crate) use loom::sync::{Mutex, MutexGuard};
#[cfg(not(all(loom, test)))]
pub(crate) use std::sync::{Mutex, MutexGuard};
