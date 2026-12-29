#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <==> 0 < steps && first < steps && pc < steps,
))]
pub(super) const fn dimensions(steps: usize, first: usize, pc: usize) -> bool {
    steps != 0 && first < steps && pc < steps
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <==> step_rows <= steps && slot_rows <= slots && pending <= steps,
))]
pub(super) const fn within_caps(
    steps: usize,
    slots: usize,
    step_rows: usize,
    slot_rows: usize,
    pending: usize,
) -> bool {
    step_rows <= steps && slot_rows <= slots && pending <= steps
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <==> key < extent,
))]
pub(super) const fn in_range(key: usize, extent: usize) -> bool {
    key < extent
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <==> left == right,
))]
pub(super) const fn same_key(left: usize, right: usize) -> bool {
    left == right
}
