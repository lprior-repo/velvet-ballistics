#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Header and index statuses are distinct wire namespaces. Byte 3 is a
/// known header (finished) but the first custom index state.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum Header {
    Pending,
    Accepted,
    Active,
    Finished,
    Unknown(u8),
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out is Pending) == (byte == 0),
    (out is Accepted) == (byte == 1),
    (out is Active) == (byte == 2),
    (out is Finished) == (byte == 3),
    (out is Unknown) == (byte > 3),
    out is Unknown ==> out == Header::Unknown(byte),
))]
pub(crate) const fn header_status(byte: u8) -> Header {
    match byte {
        0 => Header::Pending,
        1 => Header::Accepted,
        2 => Header::Active,
        3 => Header::Finished,
        _ => Header::Unknown(byte),
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (!custom || byte >= first_custom),
))]
#[cfg_attr(flux, flux_rs::sig(fn(custom: bool, byte: u8, first_custom: u8) -> bool[!custom || byte >= first_custom]))]
pub(crate) const fn index_status_allowed(custom: bool, byte: u8, first_custom: u8) -> bool {
    !custom || byte >= first_custom
}
