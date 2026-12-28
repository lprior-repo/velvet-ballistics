#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(output || retry || direct_next),
))]
pub(super) const fn plain(output: bool, retry: bool, direct_next: bool) -> bool {
    !output && !retry && !direct_next
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (right_owner && right_join),
))]
pub(super) const fn linked(right_owner: bool, right_join: bool) -> bool {
    right_owner && right_join
}
