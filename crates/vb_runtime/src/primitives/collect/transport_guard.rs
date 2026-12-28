#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == !(!entries_empty || !lineages_empty)))]
pub(super) const fn clear(entries_empty: bool, lineages_empty: bool) -> bool {
    entries_empty && lineages_empty
}
