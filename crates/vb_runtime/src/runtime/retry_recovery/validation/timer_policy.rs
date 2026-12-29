#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) struct Schedule {
    pub(crate) capacity: u16,
    pub(crate) next: u16,
    pub(crate) start: u64,
    pub(crate) deadline: u64,
    pub(crate) generation: u64,
    pub(crate) action: u16,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <==> (s.capacity == limit && s.next <= limit && s.deadline == s.start + delay
        && s.generation == seq && planned == Some(s.action)),
))]
pub(crate) fn permitted(
    s: Schedule,
    limit: u16,
    delay: u64,
    seq: u64,
    planned: Option<u16>,
) -> bool {
    s.capacity == limit
        && s.next <= limit
        && s.deadline.checked_sub(s.start) == Some(delay)
        && s.generation == seq
        && planned == Some(s.action)
}
