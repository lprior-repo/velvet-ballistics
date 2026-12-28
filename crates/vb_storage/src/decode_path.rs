#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (kind != carrier)))]
pub(crate) const fn ordinary(kind: u16, carrier: u16) -> bool {
    kind != carrier
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (kind == decoded)))]
pub(crate) const fn stable(kind: u16, decoded: u16) -> bool {
    kind == decoded
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (schema_one && (kind == decoded || shared)),
))]
pub(crate) const fn legacy(schema_one: bool, kind: u16, decoded: u16, shared: bool) -> bool {
    schema_one && (stable(kind, decoded) || shared)
}
