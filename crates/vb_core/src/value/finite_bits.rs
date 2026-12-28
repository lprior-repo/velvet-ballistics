#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Binary64 reserves the all-ones exponent for infinities and NaNs, for
/// either sign and every fraction. Signed zero and subnormals are finite.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == ((bits & 0x7ff0_0000_0000_0000u64) != 0x7ff0_0000_0000_0000u64),
))]
pub(crate) const fn accepted(bits: u64) -> bool {
    let exponent = 0x7ff0_0000_0000_0000u64;
    bits & exponent != exponent
}
