#![forbid(unsafe_code)]

/// Schedules with this key must reach validation even if the run is foreign.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == ((step, action) == (row_step, row_action)),
))]
pub(super) const fn same_action(step: u16, action: u16, row_step: u16, row_action: u16) -> bool {
    step == row_step && action == row_action
}

/// A resolution, unlike a schedule, is irrelevant outside its run.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == ((run, step, action) == (row_run, row_step, row_action)),
))]
pub(super) const fn resolves(
    run: u64,
    step: u16,
    action: u16,
    row_run: u64,
    row_step: u16,
    row_action: u16,
) -> bool {
    run == row_run && same_action(step, action, row_step, row_action)
}
