#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The catalog has already checked every required capability for membership.
/// Direct submission has no grants and therefore needs an empty requirement.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (required == granted)))]
#[cfg_attr(flux, flux_rs::sig(fn(required: usize, granted: usize) -> bool[required == granted]))]
pub(crate) const fn exact_grants(required: usize, granted: usize) -> bool {
    required == granted
}

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum Requirement {
    Refuse,
    CheckLive,
    Relaxed,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out is Refuse) == !known,
    (out is CheckLive) == (known && !relaxed),
    (out is Relaxed) == (known && relaxed),
))]
pub(crate) const fn requirement(known: bool, relaxed: bool) -> Requirement {
    if !known {
        Requirement::Refuse
    } else if relaxed {
        Requirement::Relaxed
    } else {
        Requirement::CheckLive
    }
}
