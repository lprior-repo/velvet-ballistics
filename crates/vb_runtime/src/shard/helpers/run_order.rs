#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The life cycle of a held run, as the scheduler sees it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    /// Admitted and not driven yet.
    New,
    /// Its last tick left work.
    Unfinished,
    /// It waits for something, or it is not driven from here.
    AtRest,
}

/// Whether the scheduler may drive the run now.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == !(phase is AtRest)))]
pub(crate) const fn is_ready(phase: Phase) -> bool {
    !matches!(phase, Phase::AtRest)
}
