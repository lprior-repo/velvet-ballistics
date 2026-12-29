#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) struct Identity {
    pub(super) run: u64,
    pub(super) incarnation: u16,
    pub(super) capacity: u16,
    pub(super) sequence: u64,
    pub(super) key: u128,
    pub(super) fence: u64,
    pub(super) input: u16,
    pub(super) output: u16,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (failed && !completed && attempt == authorized && same_abi
        && offered.fence > scheduled.fence
        && offered == (Identity { fence: offered.fence, ..scheduled })),
))]
pub(super) fn accepts(
    failed: bool,
    completed: bool,
    attempt: u16,
    authorized: u16,
    offered: Identity,
    scheduled: Identity,
    same_abi: bool,
) -> bool {
    failed
        && !completed
        && attempt == authorized
        && offered.run == scheduled.run
        && offered.incarnation == scheduled.incarnation
        && offered.capacity == scheduled.capacity
        && offered.sequence == scheduled.sequence
        && offered.key == scheduled.key
        && offered.fence > scheduled.fence
        && offered.input == scheduled.input
        && offered.output == scheduled.output
        && same_abi
}
