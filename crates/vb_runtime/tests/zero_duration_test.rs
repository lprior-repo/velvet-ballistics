#![forbid(unsafe_code)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::get_first,
    clippy::indexing_slicing
)]

use vb_runtime::shard::types::{TimerDeadline, TimerDuration, TimerTick};

#[test]
fn zero_duration_deadline_equals_current_tick() {
    let current_tick = TimerTick::new(100);
    let zero_dur = TimerDuration::zero();
    let deadline = TimerDeadline::from_tick_and_duration(current_tick, zero_dur);
    assert_eq!(deadline, Some(TimerDeadline::new(100)));
}

#[test]
fn zero_duration_timer_is_past_at_current_tick() {
    let current = TimerTick::new(50);
    let deadline = TimerDeadline::new(50);
    assert!(deadline.is_past(current));
}

#[test]
fn zero_duration_with_zero_tick_is_zero_deadline() {
    let tick = TimerTick::new(0);
    let dur = TimerDuration::zero();
    let deadline = TimerDeadline::from_tick_and_duration(tick, dur);
    assert_eq!(deadline, Some(TimerDeadline::new(0)));
}

#[test]
fn zero_duration_timer_is_not_past_before_current_tick() {
    let current = TimerTick::new(49);
    let deadline = TimerDeadline::new(50);
    assert!(!deadline.is_past(current));
}

#[test]
fn zero_duration_output_is_pure_function_of_inputs() {
    let tick = TimerTick::new(30);
    let dur = TimerDuration::zero();
    let r1 = TimerDeadline::from_tick_and_duration(tick, dur);
    let r2 = TimerDeadline::from_tick_and_duration(tick, dur);
    assert_eq!(r1, r2);
}

#[test]
fn zero_duration_same_input_produces_same_outcome_across_calls() {
    let tick = TimerTick::new(42);
    let dur = TimerDuration::zero();
    for _ in 0..100 {
        let deadline = TimerDeadline::from_tick_and_duration(tick, dur);
        assert_eq!(deadline, Some(TimerDeadline::new(42)));
    }
}

#[test]
fn zero_duration_with_various_current_ticks_always_equals_current() {
    for tick_val in [0u64, 1, 10, 100, 1000, u64::MAX / 2] {
        let tick = TimerTick::new(tick_val);
        let dur = TimerDuration::zero();
        let deadline = TimerDeadline::from_tick_and_duration(tick, dur);
        assert_eq!(deadline, Some(TimerDeadline::new(tick_val)));
    }
}

#[test]
fn zero_duration_does_not_create_future_deadline() -> proptest::test_runner::TestCaseResult {
    let tick = TimerTick::new(100);
    let dur = TimerDuration::zero();
    let deadline = TimerDeadline::from_tick_and_duration(tick, dur);
    proptest::prop_assert_eq!(deadline, Some(TimerDeadline::new(100)));
    let deadline = deadline
        .ok_or_else(|| "zero duration from_tick_and_duration should never overflow".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert!(deadline.is_past(TimerTick::new(100)));
    proptest::prop_assert!(deadline.is_past(TimerTick::new(101)));
    proptest::prop_assert!(!deadline.is_past(TimerTick::new(99)));
    Ok(())
}

#[test]
fn timer_duration_zero_is_identity_for_addition() {
    let tick = TimerTick::new(77);
    let zero = TimerDuration::zero();
    assert_eq!(tick.checked_add(zero), Some(tick));
}

#[test]
fn timer_duration_zero_produces_same_deadline_as_no_duration() {
    let tick = TimerTick::new(55);
    let zero = TimerDuration::zero();
    let deadline_with_zero = TimerDeadline::from_tick_and_duration(tick, zero);
    assert_eq!(deadline_with_zero, Some(TimerDeadline::new(55)));
}

#[test]
fn timer_duration_zero_as_ticks_is_zero() {
    assert_eq!(TimerDuration::zero().as_ticks(), 0);
}

#[test]
fn non_zero_duration_produces_future_deadline_when_tick_is_zero()
-> proptest::test_runner::TestCaseResult {
    let tick = TimerTick::new(0);
    let dur = TimerDuration::new(10);
    let deadline = TimerDeadline::from_tick_and_duration(tick, dur)
        .ok_or_else(|| "non-zero duration from tick 0 should not overflow".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(deadline, TimerDeadline::new(10));
    proptest::prop_assert!(!deadline.is_past(TimerTick::new(0)));
    proptest::prop_assert!(deadline.is_past(TimerTick::new(10)));
    Ok(())
}
