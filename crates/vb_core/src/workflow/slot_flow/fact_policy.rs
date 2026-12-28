#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (!checking || !absent),
))]
pub(super) const fn readable(checking: bool, absent: bool) -> bool {
    !(checking && absent)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (!checking || (kinds & !allowed & !dynamic) == 0),
))]
pub(super) const fn compatible_kinds(
    checking: bool,
    kinds: u16,
    allowed: u16,
    dynamic: u16,
) -> bool {
    !checking || kinds & !allowed & !dynamic == 0
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(prior == 0 || prior == next),
))]
pub(super) const fn conflicts(prior: u16, next: u16) -> bool {
    prior != 0 && prior != next
}
