#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(ok => ensures
    ok == (actual == expected),
))]
pub(super) const fn same_run(actual: u64, expected: u64) -> bool {
    actual == expected
}

/// The separate tail-row check enforces adjacency and excludes the sentinel.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(ok => ensures
    ok == (snapshot < row),
))]
pub(super) const fn after_snapshot(row: u64, snapshot: u64) -> bool {
    row > snapshot
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(ok => ensures
    ok == (!tail_empty || !slots_empty || !taint_empty),
))]
pub(super) const fn has_evidence(tail_empty: bool, slots_empty: bool, taint_empty: bool) -> bool {
    !(tail_empty && slots_empty && taint_empty)
}
