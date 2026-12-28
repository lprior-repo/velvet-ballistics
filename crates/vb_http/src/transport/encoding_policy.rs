#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The eight letters of `identity` may vary in case independently. Keep the
/// wire literals at the pinned call site rather than encoding ASCII numbers.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (forall|i: int| 0 <= i < 8 ==>
        (#[trigger] token@[i] == lower@[i] || token@[i] == upper@[i])),
))]
pub(crate) const fn identity(token: &[u8; 8], lower: &[u8; 8], upper: &[u8; 8]) -> bool {
    (token[0] == lower[0] || token[0] == upper[0])
        && (token[1] == lower[1] || token[1] == upper[1])
        && (token[2] == lower[2] || token[2] == upper[2])
        && (token[3] == lower[3] || token[3] == upper[3])
        && (token[4] == lower[4] || token[4] == upper[4])
        && (token[5] == lower[5] || token[5] == upper[5])
        && (token[6] == lower[6] || token[6] == upper[6])
        && (token[7] == lower[7] || token[7] == upper[7])
}
