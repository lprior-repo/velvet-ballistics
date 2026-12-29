#[path = "../src/shard/history_room.rs"]
mod history_room;

use history_room::{ENDING_ROWS, ROWS_AROUND_A_DRIVE, may_serve};

#[test]
fn reserve_ending_rows_at_the_counter_ceiling() {
    const MAX: u64 = u64::MAX;
    // The 16-row drive overhead fits in both cases, but only the first
    // leaves all four ending rows. Saturating the total would admit both.
    assert!(may_serve(MAX - 20, ROWS_AROUND_A_DRIVE, ENDING_ROWS, MAX));
    assert!(!may_serve(MAX - 19, ROWS_AROUND_A_DRIVE, ENDING_ROWS, MAX));

    // Zero service must not hide underflow in either reservation step.
    assert!(!may_serve(MAX, 0, 0, 0));
    assert!(!may_serve(1, 0, MAX, MAX));
}
