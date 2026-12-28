#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Whether the contract at this place of the table is the one of the action
/// with the same number. An action finds its contract by its number alone.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (place == id)))]
pub(super) fn is_in_place(place: usize, id: u16) -> bool {
    place == usize::from(id)
}

/// What a contract promises about a second run of its action.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Promise {
    /// Its retry rule allows a second run, with or without a key.
    pub(super) allowed: bool,
    /// A second run has the effect of one.
    pub(super) harmless: bool,
}

/// Whether a step with this action may be bound to its contract.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (retried ==> promise.allowed && promise.harmless),
))]
pub(super) const fn may_bind(retried: bool, promise: Promise) -> bool {
    !retried || (promise.allowed && promise.harmless)
}
