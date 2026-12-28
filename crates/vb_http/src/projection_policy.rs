#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum Projection {
    Status,
    Media,
    Decode,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == Projection::Status) == (status != 200),
    (out == Projection::Decode) == (status == 200 && json),
))]
pub(crate) const fn select(status: u16, json: bool) -> Projection {
    if status != 200 {
        Projection::Status
    } else if !json {
        Projection::Media
    } else {
        Projection::Decode
    }
}

/// Zero workflows is a successful observation, not a missing value.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (0 <= value)))]
pub(crate) const fn countable(value: i64) -> bool {
    value >= 0
}
