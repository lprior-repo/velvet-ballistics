#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum Identity {
    WrongRun,
    WrongField,
    Exact,
}

/// The run is authoritative even if the secondary field is malformed.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out is WrongRun) == (owner != run),
    (out is WrongField) == (owner == run && actual != expected),
    (out is Exact) == (owner == run && actual == expected),
))]
pub(crate) const fn identify(owner: u64, run: u64, actual: u64, expected: u64) -> Identity {
    if !same_owner(owner, run) {
        Identity::WrongRun
    } else if !same_field(actual, expected) {
        Identity::WrongField
    } else {
        Identity::Exact
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (owner == run)))]
pub(crate) const fn same_owner(owner: u64, run: u64) -> bool {
    owner == run
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (actual == expected)))]
pub(crate) const fn same_field(actual: u64, expected: u64) -> bool {
    actual == expected
}
