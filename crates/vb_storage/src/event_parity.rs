#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum Parity {
    Exact,
    Shared,
    Mismatch,
}

/// The compatibility classifier requires schema one even for an exact tag.
/// Decoding has already checked the schema and only gates aliases on it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out is Exact) == (schema_ok && same),
    (out is Shared) == (schema_ok && !same && alias),
    (out is Mismatch) == (!schema_ok || (!same && !alias)),
))]
pub(crate) const fn parity(schema_ok: bool, same: bool, alias: bool) -> Parity {
    if !schema_ok {
        Parity::Mismatch
    } else if same {
        Parity::Exact
    } else if alias {
        Parity::Shared
    } else {
        Parity::Mismatch
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (run != 0 && seq != u64::MAX && attempt),
))]
pub(crate) const fn valid_event(run: u64, seq: u64, attempt: bool) -> bool {
    run != 0 && seq != u64::MAX && attempt
}
