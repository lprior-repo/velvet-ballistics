#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Read {
    Missing,
    Empty,
    Present,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == Read::Empty) == (initialized == Some(false)),
    (out == Read::Present) == (initialized == Some(true) && marked),
    (out == Read::Missing) == (initialized is None || (initialized == Some(true) && !marked)),
))]
pub(super) const fn classify(initialized: Option<bool>, marked: bool) -> Read {
    match initialized {
        Some(false) => Read::Empty,
        Some(true) if marked => Read::Present,
        _ => Read::Missing,
    }
}
