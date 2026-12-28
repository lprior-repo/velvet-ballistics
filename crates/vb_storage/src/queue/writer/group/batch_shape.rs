#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Admission {
    Invalid,
    Empty,
    Plain,
    Validate,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out is Invalid) == (empty && inputs),
    (out is Empty) == (empty && !inputs),
    (out is Plain) == (!empty && !inputs),
    (out is Validate) == (!empty && inputs),
))]
pub(super) const fn admission(empty: bool, inputs: bool) -> Admission {
    match (empty, inputs) {
        (true, true) => Admission::Invalid,
        (true, false) => Admission::Empty,
        (false, true) => Admission::Validate,
        (false, false) => Admission::Plain,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (position == 0)))]
#[cfg_attr(flux, flux_rs::sig(fn(position: usize) -> bool[position == 0]))]
pub(super) const fn batch_head(position: usize) -> bool {
    position == 0
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Group {
    Single,
    Start,
    Member,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out is Single) == (count == 1),
    (out is Start) == (count != 1 && position == 0),
    (out is Member) == (count != 1 && position != 0),
))]
pub(super) const fn group_at(position: usize, count: usize) -> Group {
    if singleton(count) {
        Group::Single
    } else if batch_head(position) {
        Group::Start
    } else {
        Group::Member
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (count == 1)))]
#[cfg_attr(flux, flux_rs::sig(fn(count: usize) -> bool[count == 1]))]
const fn singleton(count: usize) -> bool {
    count == 1
}
