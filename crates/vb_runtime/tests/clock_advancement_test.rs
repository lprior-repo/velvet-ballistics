#![forbid(unsafe_code)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::get_first,
    clippy::indexing_slicing
)]

use vb_runtime::shard::types::{Shard, ShardConfig, TimerTick};

#[test]
fn advance_clock_to_rejects_backward_tick_returns_error() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.advance_clock_to(TimerTick::new(100)), Ok(()));
    let result = shard.advance_clock_to(TimerTick::new(50));
    proptest::prop_assert_eq!(result, Err(vb_runtime::RuntimeError::InvalidTimerFire));
    proptest::prop_assert_eq!(shard.current_tick(), TimerTick::new(100));
    Ok(())
}

#[test]
fn advance_clock_to_backward_tick_preserves_current_tick() -> proptest::test_runner::TestCaseResult
{
    let mut shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.advance_clock_to(TimerTick::new(1000)), Ok(()));
    proptest::prop_assert_eq!(
        shard.advance_clock_to(TimerTick::new(500)),
        Err(vb_runtime::RuntimeError::InvalidTimerFire)
    );
    proptest::prop_assert_eq!(shard.current_tick(), TimerTick::new(1000));
    Ok(())
}

#[test]
fn advance_clock_to_rejects_single_tick_backward() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.advance_clock_to(TimerTick::new(10)), Ok(()));
    proptest::prop_assert_eq!(
        shard.advance_clock_to(TimerTick::new(9)),
        Err(vb_runtime::RuntimeError::InvalidTimerFire)
    );
    proptest::prop_assert_eq!(shard.current_tick(), TimerTick::new(10));
    Ok(())
}

#[test]
fn advance_clock_to_same_tick_is_noop() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.advance_clock_to(TimerTick::new(42)), Ok(()));
    proptest::prop_assert_eq!(shard.advance_clock_to(TimerTick::new(42)), Ok(()));
    proptest::prop_assert_eq!(shard.current_tick(), TimerTick::new(42));
    Ok(())
}

#[test]
fn advance_clock_to_same_zero_tick_is_noop() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.current_tick(), TimerTick::new(0));
    proptest::prop_assert_eq!(shard.advance_clock_to(TimerTick::new(0)), Ok(()));
    proptest::prop_assert_eq!(shard.current_tick(), TimerTick::new(0));
    Ok(())
}

#[test]
fn advance_clock_to_forward_increments_current_tick() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.advance_clock_to(TimerTick::new(50)), Ok(()));
    proptest::prop_assert_eq!(shard.current_tick(), TimerTick::new(50));
    proptest::prop_assert_eq!(shard.advance_clock_to(TimerTick::new(100)), Ok(()));
    proptest::prop_assert_eq!(shard.current_tick(), TimerTick::new(100));
    Ok(())
}

#[test]
fn advance_clock_to_multiple_forward_steps_are_monotonic() -> proptest::test_runner::TestCaseResult
{
    let mut shard = Shard::new(ShardConfig::default())?;
    let ticks = [1u64, 5, 10, 50, 100, 500, 1000];
    for (i, &tick) in ticks.iter().enumerate() {
        proptest::prop_assert_eq!(shard.advance_clock_to(TimerTick::new(tick)), Ok(()));
        proptest::prop_assert_eq!(shard.current_tick(), TimerTick::new(tick));
        if i > 0 {
            proptest::prop_assert!(tick >= ticks[i - 1]);
        }
    }
    Ok(())
}

#[test]
fn advance_clock_to_large_jump_succeeds() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.advance_clock_to(TimerTick::new(0)), Ok(()));
    proptest::prop_assert_eq!(shard.advance_clock_to(TimerTick::new(1_000_000)), Ok(()));
    proptest::prop_assert_eq!(shard.current_tick(), TimerTick::new(1_000_000));
    Ok(())
}

#[test]
fn advance_clock_to_accepts_max_u64_tick() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.advance_clock_to(TimerTick::new(u64::MAX)), Ok(()));
    proptest::prop_assert_eq!(shard.current_tick(), TimerTick::new(u64::MAX));
    Ok(())
}

#[test]
fn advance_clock_to_max_tick_then_reject_any_subsequent() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.advance_clock_to(TimerTick::new(u64::MAX)), Ok(()));
    proptest::prop_assert_eq!(
        shard.advance_clock_to(TimerTick::new(u64::MAX - 1)),
        Err(vb_runtime::RuntimeError::InvalidTimerFire)
    );
    proptest::prop_assert_eq!(shard.advance_clock_to(TimerTick::new(u64::MAX)), Ok(()));
    Ok(())
}

#[test]
fn current_tick_starts_at_zero_for_new_shard() -> proptest::test_runner::TestCaseResult {
    let shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.current_tick(), TimerTick::new(0));
    Ok(())
}

#[test]
fn current_tick_returns_consistent_value() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.advance_clock_to(TimerTick::new(77)), Ok(()));
    for _ in 0..10 {
        proptest::prop_assert_eq!(shard.current_tick(), TimerTick::new(77));
    }
    Ok(())
}

#[test]
fn shard_status_available_after_clock_advance() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.advance_clock_to(TimerTick::new(100)), Ok(()));
    let status = shard.status();
    proptest::prop_assert!(status.running);
    Ok(())
}
