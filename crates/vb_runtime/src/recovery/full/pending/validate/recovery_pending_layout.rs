#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A missing step, another node kind or a discarded output has no Do layout.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (layout == Some((action, input, output))),
))]
pub(super) const fn slots(
    layout: Option<(u16, u16, u16)>,
    action: u16,
    input: u16,
    output: u16,
) -> bool {
    match layout {
        Some((a, i, o)) => a == action && i == input && o == output,
        None => false,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Abi {
    Missing,
    Mismatch,
    Match,
}

/// `expected` records (nonzero, equals the recorded digest) for the first pin.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out is Missing) == (found_zero || expected is None),
    (out is Match) == (!found_zero && expected == Some((true, true))),
    (out is Mismatch) == (!found_zero && expected is Some && expected != Some((true, true))),
))]
pub(super) const fn abi(found_zero: bool, expected: Option<(bool, bool)>) -> Abi {
    match (found_zero, expected) {
        (true, _) | (_, None) => Abi::Missing,
        (false, Some((true, true))) => Abi::Match,
        (false, Some(_)) => Abi::Mismatch,
    }
}
