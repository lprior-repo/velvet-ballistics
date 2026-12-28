#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (slot && body && done && lo < check && check < hi),
))]
#[cfg_attr(flux, flux_rs::sig(fn(slot: bool, body: bool, done: bool, lo: usize, check: usize, hi: usize) -> bool[slot && body && done && lo < check && check < hi]))]
pub(super) const fn paired(
    slot: bool,
    body: bool,
    done: bool,
    lo: usize,
    check: usize,
    hi: usize,
) -> bool {
    slot && body && done && lo < check && check < hi
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (kind && start && body),
))]
#[cfg_attr(flux, flux_rs::sig(fn(kind: bool, start: bool, body: bool) -> bool[kind && start && body]))]
pub(super) const fn enters(kind: bool, start: bool, body: bool) -> bool {
    kind && start && body
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (done || finish || (error && later)),
))]
#[cfg_attr(flux, flux_rs::sig(fn(done: bool, finish: bool, error: bool, later: bool) -> bool[done || finish || (error && later)]))]
pub(super) const fn exits(done: bool, finish: bool, error: bool, later: bool) -> bool {
    done || finish || (error && later)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (!inside || !handler),
))]
#[cfg_attr(flux, flux_rs::sig(fn(inside: bool, handler: bool) -> bool[!inside || !handler]))]
pub(super) const fn supported(inside: bool, handler: bool) -> bool {
    !(inside && handler)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (lo <= target && target == body && end <= hi),
))]
#[cfg_attr(flux, flux_rs::sig(fn(lo: u16, hi: u16, body: u16, end: u16, target: u16) -> bool[lo <= target && target == body && end <= hi]))]
pub(super) const fn owns(lo: u16, hi: u16, body: u16, end: u16, target: u16) -> bool {
    body == target && lo <= body && end <= hi
}
