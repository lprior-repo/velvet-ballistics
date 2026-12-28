#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What the store says about the emergency deny.
#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Marker {
    Missing,
    Active,
    Malformed,
    OtherVersion(u8),
}

/// Reads the marker row. Only a store without the row says that the deny is
/// off: whatever else lies there is the deny or damage.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == match row {
        None => Marker::Missing,
        Some(bytes) => if bytes@.len() != 1 {
            Marker::Malformed
        } else if bytes@[0] == version {
            Marker::Active
        } else {
            Marker::OtherVersion(bytes@[0])
        },
    },
))]
pub(super) const fn read(row: Option<&[u8]>, version: u8) -> Marker {
    let Some(bytes) = row else {
        return Marker::Missing;
    };
    match bytes.first() {
        Some(found) if bytes.len() == 1 => {
            if *found == version {
                Marker::Active
            } else {
                Marker::OtherVersion(*found)
            }
        }
        _ => Marker::Malformed,
    }
}
