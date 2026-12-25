#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Settlement {
    Applied,
    Refused,
    Stop,
}

/// A delivery that was acknowledged before it ran may be dropped only when it
/// was refused before anything reached the journal.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == Settlement::Applied) == !failed,
    (out == Settlement::Refused) == (failed && refusal && before == after),
    (out == Settlement::Stop) == (failed && !(refusal && before == after)),
))]
pub(super) const fn settle(failed: bool, refusal: bool, before: u64, after: u64) -> Settlement {
    if !failed {
        Settlement::Applied
    } else if refusal && before == after {
        Settlement::Refused
    } else {
        Settlement::Stop
    }
}
