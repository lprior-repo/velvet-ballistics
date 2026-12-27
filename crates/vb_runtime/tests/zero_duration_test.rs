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
    let deadline = current_tick
        .checked_add(zero_dur)
        .map(|end| TimerDeadline::new(end.get()));
    assert_eq!(deadline, Some(TimerDeadline::new(100)));
}

#[test]
fn zero_duration_with_zero_tick_is_zero_deadline() {
    let tick = TimerTick::new(0);
    let dur = TimerDuration::zero();
    let deadline = tick
        .checked_add(dur)
        .map(|end| TimerDeadline::new(end.get()));
    assert_eq!(deadline, Some(TimerDeadline::new(0)));
}

#[test]
fn zero_duration_output_is_pure_function_of_inputs() {
    let tick = TimerTick::new(30);
    let dur = TimerDuration::zero();
    let r1 = tick
        .checked_add(dur)
        .map(|end| TimerDeadline::new(end.get()));
    let r2 = tick
        .checked_add(dur)
        .map(|end| TimerDeadline::new(end.get()));
    assert_eq!(r1, r2);
}

#[test]
fn zero_duration_same_input_produces_same_outcome_across_calls() {
    let tick = TimerTick::new(42);
    let dur = TimerDuration::zero();
    for _ in 0..100 {
        let deadline = tick
            .checked_add(dur)
            .map(|end| TimerDeadline::new(end.get()));
        assert_eq!(deadline, Some(TimerDeadline::new(42)));
    }
}

#[test]
fn zero_duration_with_various_current_ticks_always_equals_current() {
    for tick_val in [0u64, 1, 10, 100, 1000, u64::MAX / 2] {
        let tick = TimerTick::new(tick_val);
        let dur = TimerDuration::zero();
        let deadline = tick
            .checked_add(dur)
            .map(|end| TimerDeadline::new(end.get()));
        assert_eq!(deadline, Some(TimerDeadline::new(tick_val)));
    }
}

#[test]
fn zero_duration_does_not_create_future_deadline() -> proptest::test_runner::TestCaseResult {
    let tick = TimerTick::new(100);
    let dur = TimerDuration::zero();
    let deadline = tick
        .checked_add(dur)
        .map(|end| TimerDeadline::new(end.get()));
    proptest::prop_assert_eq!(deadline, Some(TimerDeadline::new(100)));
    let deadline = deadline
        .ok_or_else(|| "zero duration addition should never overflow".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert!(TimerTick::new(100) >= TimerTick::new(deadline.get()));
    proptest::prop_assert!(TimerTick::new(101) >= TimerTick::new(deadline.get()));
    proptest::prop_assert!(TimerTick::new(99) < TimerTick::new(deadline.get()));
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
    let deadline_with_zero = tick
        .checked_add(zero)
        .map(|end| TimerDeadline::new(end.get()));
    assert_eq!(deadline_with_zero, Some(TimerDeadline::new(55)));
}

#[test]
fn timer_duration_zero_get_is_zero() {
    assert_eq!(TimerDuration::zero().get(), 0);
}

#[test]
fn non_zero_duration_produces_future_deadline_when_tick_is_zero()
-> proptest::test_runner::TestCaseResult {
    let tick = TimerTick::new(0);
    let dur = TimerDuration::new(10);
    let deadline = tick
        .checked_add(dur)
        .map(|end| TimerDeadline::new(end.get()))
        .ok_or_else(|| "non-zero duration from tick 0 should not overflow".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(deadline, TimerDeadline::new(10));
    proptest::prop_assert!(TimerTick::new(0) < TimerTick::new(deadline.get()));
    proptest::prop_assert!(TimerTick::new(10) >= TimerTick::new(deadline.get()));
    Ok(())
}
