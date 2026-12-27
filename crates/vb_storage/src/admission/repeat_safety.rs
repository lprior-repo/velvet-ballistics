#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Recovery may send an action a second time, so an action with an outside
/// effect is admitted only when a repeat is allowed and changes nothing.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (!has_effect || (retry_allowed && repeat_is_harmless)),
))]
pub(super) const fn admits(
    has_effect: bool,
    retry_allowed: bool,
    repeat_is_harmless: bool,
) -> bool {
    !has_effect || (retry_allowed && repeat_is_harmless)
}
