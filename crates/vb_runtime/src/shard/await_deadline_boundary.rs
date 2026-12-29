use super::await_deadline::{due_at, remaining_ms};

#[test]
fn saturated_due_time_still_covers_the_last_clock_tick() {
    let due = due_at(u64::MAX, 2);
    assert_eq!(due, u64::MAX);
    assert_eq!(remaining_ms(u64::MAX, due, 2), 1);
    assert_eq!(remaining_ms(u64::MAX, due, 0), 0);
    // A clock reset must cap the delay before the inclusive tick can overflow.
    assert_eq!(remaining_ms(0, due, 2), 2);
}

#[test]
fn remaining_delay_includes_the_due_tick_but_not_the_next() {
    let due = due_at(10, 5);
    assert_eq!(due, 15);
    assert_eq!(remaining_ms(13, due, 5), 3);
    assert_eq!(remaining_ms(15, due, 5), 1);
    assert_eq!(remaining_ms(16, due, 5), 0);
}
