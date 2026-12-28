#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (owner == expected_owner && entry == expected_entry),
))]
#[cfg_attr(flux, flux_rs::sig(fn(owner: u16, entry: u16, expected_owner: u16, expected_entry: u16) -> bool[owner == expected_owner && entry == expected_entry]))]
pub(super) const fn same_lane(
    owner: u16,
    entry: u16,
    expected_owner: u16,
    expected_entry: u16,
) -> bool {
    owner == expected_owner && entry == expected_entry
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (owner == expected),
))]
#[cfg_attr(flux, flux_rs::sig(fn(owner: u16, expected: u16) -> bool[owner == expected]))]
pub(super) const fn belongs(owner: u16, expected: u16) -> bool {
    expected == owner
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (right_join && root && seen),
))]
#[cfg_attr(flux, flux_rs::sig(fn(right_join: bool, root: bool, seen: bool) -> bool[right_join && root && seen]))]
pub(super) const fn covered(right_join: bool, root: bool, seen: bool) -> bool {
    right_join && root && seen
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (!first_success || observed),
))]
#[cfg_attr(flux, flux_rs::sig(fn(first_success: bool, observed: bool) -> bool[!first_success || observed]))]
pub(super) const fn ready(first_success: bool, observed: bool) -> bool {
    !(first_success && !observed)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    !out == (origin + 1 <= target),
))]
#[cfg_attr(flux, flux_rs::sig(fn(origin: u16, target: u16) -> bool[origin >= target]))]
pub(super) const fn needs_backedge(origin: u16, target: u16) -> bool {
    target <= origin
}
