#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Multiplier of the round that takes in the step. It is odd and larger than any step,
/// so two calls of one sequence number that differ in step or action get two keys.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) const STEP_MULTIPLIER: u128 = 0x7a13_9c5e_f04d_8b27;

/// One round of the action key: the next field takes the low digits, as in a number
/// written in base `multiplier`, modulo 2^128.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out as int == (key as int * multiplier as int + field as int) % 0x1_0000_0000_0000_0000_0000_0000_0000_0000int,
))]
pub(super) const fn absorb(key: u128, multiplier: u128, field: u128) -> u128 {
    key.wrapping_mul(multiplier).wrapping_add(field)
}
