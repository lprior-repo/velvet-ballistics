#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

use crate::frame::StepState;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainStep {
    Recovered,
    Follow,
    Unrecovered,
}

/// Decides what the handler of a failed step proves when its region is re-armed: a handler
/// that succeeded recovered the failure, a handler that failed hands the question to its own
/// handler, and a handler outside the region recovers nothing inside it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == ChainStep::Recovered <==> (owned && handler == StepState::Succeeded),
    out == ChainStep::Follow <==> (owned && handler == StepState::Failed),
))]
#[must_use]
pub const fn chain_step(owned: bool, handler: StepState) -> ChainStep {
    match handler {
        StepState::Succeeded if owned => ChainStep::Recovered,
        StepState::Failed if owned => ChainStep::Follow,
        _ => ChainStep::Unrecovered,
    }
}
