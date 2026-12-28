#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{
    EventSeq, constants::CURRENT_SCHEMA_VERSION, error::JournalError, events::JournalEvent,
    journal::FjallJournal,
};
use vb_core::RunId;
mod schema_transition;

include!("compat/version.rs");

include!("compat/class.rs");

include!("compat/boundary.rs");

include!("compat/rule.rs");

include!("compat/decision.rs");

include!("compat/gates.rs");

#[cfg(test)]
#[allow(clippy::indexing_slicing)]
mod tests;
