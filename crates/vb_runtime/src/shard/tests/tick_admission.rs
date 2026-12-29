use crate::engine::drive::loop_step::tick_rows::{may_start_step, tick_row_limit, units_within};

#[test]
fn zero_cost_step_does_not_reopen_an_overdrawn_tick() {
    let room = 0xffff_ffff_usize;
    let limit = tick_row_limit(usize::MAX, room, room - 1);
    assert_eq!(limit, 1);
    // A zero-cost step fits at the boundary but cannot repair a prior overrun.
    // Neither result gives the driver a positive unit budget for divisor zero.
    assert!(may_start_step(limit, limit, 0));
    assert!(!may_start_step(room, limit, 0));
    assert_eq!(units_within(limit, 0), 0);
}
