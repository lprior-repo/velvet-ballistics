#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (major && minor && patch)))]
pub(super) const fn current(major: bool, minor: bool, patch: bool) -> bool {
    major && minor && patch
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (accepted || !strict)))]
pub(super) const fn publish(strict: bool, accepted: bool) -> bool {
    !strict || accepted
}
