#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(required && !inline && !cold),
))]
pub(super) const fn omittable(required: bool, inline: bool, cold: bool) -> bool {
    !required || inline || cold
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(inline && cold),
))]
pub(super) const fn unambiguous(inline: bool, cold: bool) -> bool {
    !inline || !cold
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (present ==> supported),
))]
pub(super) const fn applicable(present: bool, supported: bool) -> bool {
    !present || supported
}
