#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use vb_core::action::{
    ActionFailure, ActionFailureCode, RetryPolicy as VbRetryPolicy, RetrySafety,
};
use vb_core::errors::CoreError;
use vb_core::ids::RunId;
use vb_core::value::Taint;
use vb_runtime::engine::{
    RetryCursor, RetryPolicy as EngineRetryPolicy, RetryPolicyLimits, RetryPolicyMathError,
};
use vb_runtime::primitives::retry::{
    DelayStrategy, RetryDecision, RetryPolicy, RetryPolicyError, RetryState, compute_delay,
    evaluate_retry, exhaustion_error, is_failure_retriable,
};
use vb_runtime::shard::timer_wheel::{TimerEntry, TimerWheel, TimerWheelError};
use vb_runtime::shard::types::PendingTimerKind;

fn make_run(id: u64) -> RunId {
    RunId::new(id)
}

fn retryable_failure(code: ActionFailureCode) -> ActionFailure {
    ActionFailure {
        code,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    }
}

fn non_retryable_failure(code: ActionFailureCode) -> ActionFailure {
    ActionFailure {
        code,
        retry_policy: VbRetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    }
}

mod collect_expired_keys_purity {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;

    #[test]
    fn fire_expired_on_empty_wheel_returns_empty_vector()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let fired = wheel.fire_expired(Instant::now());
        try_assert_eq!(fired, Vec::new())?;
        try_assert_eq!(wheel.len(), 0)?;
        ensure!(wheel.is_empty())?;

        Ok(())
    }

    #[test]
    fn fire_expired_at_far_future_returns_empty_and_preserves_entries()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let now = Instant::now();
        let far_future = now + Duration::from_secs(3600);
        wheel
            .insert(make_run(1), far_future, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        try_assert_eq!(wheel.len(), 1)?;
        let fired = wheel.fire_expired(now);
        try_assert_eq!(fired, Vec::new())?;
        try_assert_eq!(wheel.len(), 1)?;

        Ok(())
    }

    #[test]
    fn fire_expired_at_very_distant_future_returns_empty()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let now = Instant::now();
        let d1 = now + Duration::from_secs(100);
        let d2 = now + Duration::from_secs(200);
        wheel
            .insert(make_run(1), d1, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(2), d2, PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        let fired = wheel.fire_expired(now);
        try_assert_eq!(fired, Vec::new())?;
        try_assert_eq!(wheel.len(), 2)?;

        Ok(())
    }

    #[test]
    fn fire_expired_at_past_instant_fires_only_past_entries()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let now = Instant::now();
        let past = now - Duration::from_millis(100);
        let future = now + Duration::from_secs(60);
        wheel
            .insert(make_run(1), past, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(2), future, PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        let fired = wheel.fire_expired(now);
        try_assert_eq!(fired.len(), 1)?;
        try_assert_eq!(
            fired.first().ok_or("missing fired entry 0")?.run,
            make_run(1)
        )?;
        try_assert_eq!(wheel.len(), 1)?;
        try_assert_eq!(wheel.get_kind(make_run(2)), Some(PendingTimerKind::Ask))?;

        Ok(())
    }

    #[test]
    fn fire_expired_at_exact_deadline_fires_entry()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let deadline = Instant::now();
        wheel
            .insert(make_run(1), deadline, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        let fired = wheel.fire_expired(deadline);
        try_assert_eq!(fired.len(), 1)?;
        try_assert_eq!(
            fired.first().ok_or("missing fired entry 0")?.run,
            make_run(1)
        )?;
        try_assert_eq!(
            fired.first().ok_or("missing fired entry 0")?.kind,
            PendingTimerKind::Wait
        )?;
        ensure!(wheel.is_empty())?;

        Ok(())
    }

    #[test]
    fn fire_expired_drains_all_expired_from_both_indices()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let now = Instant::now();
        let d1 = now - Duration::from_millis(200);
        let d2 = now - Duration::from_millis(100);
        let d3 = now - Duration::from_millis(50);
        wheel
            .insert(make_run(1), d1, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(2), d2, PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(3), d3, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        let fired = wheel.fire_expired(now);
        try_assert_eq!(fired.len(), 3)?;
        ensure!(wheel.is_empty())?;
        try_assert_eq!(wheel.get_entry(make_run(1)), None)?;
        try_assert_eq!(wheel.get_entry(make_run(2)), None)?;
        try_assert_eq!(wheel.get_entry(make_run(3)), None)?;

        Ok(())
    }

    #[test]
    fn fire_expired_preserves_future_entries_after_removing_expired()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let now = Instant::now();
        let past = now - Duration::from_millis(50);
        let future = now + Duration::from_secs(10);
        wheel
            .insert(make_run(1), past, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(2), future, PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        let fired = wheel.fire_expired(now);
        try_assert_eq!(fired.len(), 1)?;
        try_assert_eq!(wheel.len(), 1)?;
        try_assert_eq!(
            wheel.get_entry(make_run(2)).map(|e| e.run),
            Some(make_run(2))
        )?;

        Ok(())
    }

    #[test]
    fn fire_expired_multiple_runs_at_same_deadline_all_fire()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let deadline = Instant::now();
        wheel
            .insert(make_run(1), deadline, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(2), deadline, PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(3), deadline, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(4), deadline, PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(5), deadline, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        let fired = wheel.fire_expired(deadline);
        try_assert_eq!(fired.len(), 5)?;
        ensure!(wheel.is_empty())?;

        Ok(())
    }

    #[test]
    fn fire_expired_deadline_bucket_removed_when_empty()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let now = Instant::now();
        let past = now - Duration::from_millis(10);
        wheel
            .insert(make_run(1), past, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        try_assert_eq!(wheel.len(), 1)?;
        let _ = wheel.fire_expired(now);
        try_assert_eq!(wheel.len(), 0)?;
        try_assert_eq!(wheel.next_deadline(), None)?;

        Ok(())
    }

    #[test]
    fn fire_expired_is_idempotent_on_empty_wheel()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let now = Instant::now();
        let fired1 = wheel.fire_expired(now);
        let fired2 = wheel.fire_expired(now);
        let fired3 = wheel.fire_expired(now + Duration::from_secs(3600));
        try_assert_eq!(fired1, Vec::new())?;
        try_assert_eq!(fired2, Vec::new())?;
        try_assert_eq!(fired3, Vec::new())?;
        try_assert_eq!(wheel.len(), 0)?;

        Ok(())
    }

    #[test]
    fn fire_expired_pure_collection_via_observable_len_after_single_fire()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let now = Instant::now();
        let past = now - Duration::from_millis(1);
        wheel
            .insert(make_run(1), past, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        let fired1 = wheel.fire_expired(now);
        try_assert_eq!(fired1.len(), 1)?;
        let fired2 = wheel.fire_expired(now);
        try_assert_eq!(fired2, Vec::new())?;
        ensure!(wheel.is_empty())?;

        Ok(())
    }

    #[test]
    fn fire_expired_preserves_entry_kind_and_generation()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let now = Instant::now();
        let past = now - Duration::from_millis(10);
        wheel
            .insert(make_run(42), past, PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        let fired = wheel.fire_expired(now);
        try_assert_eq!(fired.len(), 1)?;
        try_assert_eq!(
            fired.first().ok_or("missing fired entry 0")?.run,
            make_run(42)
        )?;
        try_assert_eq!(
            fired.first().ok_or("missing fired entry 0")?.kind,
            PendingTimerKind::Ask
        )?;
        try_assert_eq!(fired.first().ok_or("missing fired entry 0")?.generation, 1)?;
        try_assert_eq!(fired.first().ok_or("missing fired entry 0")?.deadline, past)?;

        Ok(())
    }

    #[test]
    fn fire_expired_staggered_deadlines_partial_fire()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let base = Instant::now();
        let d1 = base - Duration::from_millis(30);
        let d2 = base - Duration::from_millis(20);
        let d3 = base - Duration::from_millis(10);
        let d4 = base + Duration::from_millis(10);
        wheel
            .insert(make_run(1), d1, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(2), d2, PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(3), d3, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(4), d4, PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        let mid = base - Duration::from_millis(15);
        let fired = wheel.fire_expired(mid);
        try_assert_eq!(fired.len(), 2)?;
        try_assert_eq!(wheel.len(), 2)?;

        Ok(())
    }
}

mod compute_delay_loop_bounds {
    use velvet_ballistics_workspace_tests::try_assert_eq;

    use super::*;

    fn policy_with(
        max_attempts: u16,
        delay_ms: u32,
        multiplier: u32,
        strategy: DelayStrategy,
    ) -> Result<RetryPolicy, String> {
        RetryPolicy::new(max_attempts, delay_ms, multiplier, strategy)
            .map_err(|e| format!("test policy: {e:?}"))
    }

    #[test]
    fn compute_delay_none_always_zero_for_all_attempts()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_with(3, 100, 1, DelayStrategy::None)?;
        try_assert_eq!(compute_delay(&policy, 0), 0)?;
        try_assert_eq!(compute_delay(&policy, 1), 0)?;
        try_assert_eq!(compute_delay(&policy, 2), 0)?;
        try_assert_eq!(compute_delay(&policy, 10), 0)?;
        try_assert_eq!(compute_delay(&policy, 100), 0)?;

        Ok(())
    }

    #[test]
    fn compute_delay_fixed_always_returns_base_delay()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_with(5, 250, 1, DelayStrategy::Fixed)?;
        try_assert_eq!(compute_delay(&policy, 0), 250)?;
        try_assert_eq!(compute_delay(&policy, 1), 250)?;
        try_assert_eq!(compute_delay(&policy, 2), 250)?;
        try_assert_eq!(compute_delay(&policy, 3), 250)?;
        try_assert_eq!(compute_delay(&policy, 100), 250)?;

        Ok(())
    }

    #[test]
    fn compute_delay_fixed_with_zero_base() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_with(3, 0, 2, DelayStrategy::Fixed)?;
        try_assert_eq!(compute_delay(&policy, 1), 0)?;
        try_assert_eq!(compute_delay(&policy, 5), 0)?;

        Ok(())
    }

    #[test]
    fn compute_delay_fixed_with_max_base() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_with(3, u32::MAX, 1, DelayStrategy::Fixed)?;
        try_assert_eq!(compute_delay(&policy, 1), u32::MAX)?;
        try_assert_eq!(compute_delay(&policy, 100), u32::MAX)?;

        Ok(())
    }

    #[test]
    fn compute_delay_exponential_attempt_1_returns_base()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_with(5, 100, 2, DelayStrategy::ExponentialBackoff)?;
        try_assert_eq!(compute_delay(&policy, 1), 100)?;

        Ok(())
    }

    #[test]
    fn compute_delay_exponential_doubles_each_step()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_with(5, 100, 2, DelayStrategy::ExponentialBackoff)?;
        try_assert_eq!(compute_delay(&policy, 1), 100)?;
        try_assert_eq!(compute_delay(&policy, 2), 200)?;
        try_assert_eq!(compute_delay(&policy, 3), 400)?;
        try_assert_eq!(compute_delay(&policy, 4), 800)?;

        Ok(())
    }

    #[test]
    fn compute_delay_exponential_with_multiplier_3()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_with(5, 50, 3, DelayStrategy::ExponentialBackoff)?;
        try_assert_eq!(compute_delay(&policy, 1), 50)?;
        try_assert_eq!(compute_delay(&policy, 2), 150)?;
        try_assert_eq!(compute_delay(&policy, 3), 450)?;

        Ok(())
    }

    #[test]
    fn compute_delay_exponential_with_multiplier_10()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_with(4, 2, 10, DelayStrategy::ExponentialBackoff)?;
        try_assert_eq!(compute_delay(&policy, 1), 2)?;
        try_assert_eq!(compute_delay(&policy, 2), 20)?;
        try_assert_eq!(compute_delay(&policy, 3), 200)?;

        Ok(())
    }

    #[test]
    fn compute_delay_exponential_saturates_at_u32_max_on_overflow()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_with(100, u32::MAX, 2, DelayStrategy::ExponentialBackoff)?;
        try_assert_eq!(compute_delay(&policy, 1), u32::MAX)?;
        try_assert_eq!(compute_delay(&policy, 2), u32::MAX)?;

        Ok(())
    }

    #[test]
    fn compute_delay_exponential_saturates_at_second_multiplication()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let over_half = u32::MAX / 2 + 1;
        let policy = policy_with(4, over_half, 2, DelayStrategy::ExponentialBackoff)?;
        try_assert_eq!(compute_delay(&policy, 1), over_half)?;
        try_assert_eq!(compute_delay(&policy, 2), u32::MAX)?;

        Ok(())
    }

    #[test]
    fn compute_delay_exponential_zero_base_stays_zero()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_with(5, 0, 2, DelayStrategy::ExponentialBackoff)?;
        try_assert_eq!(compute_delay(&policy, 1), 0)?;
        try_assert_eq!(compute_delay(&policy, 5), 0)?;
        try_assert_eq!(compute_delay(&policy, 100), 0)?;

        Ok(())
    }

    #[test]
    fn compute_delay_exponential_multiplier_1_is_constant()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_with(5, 77, 1, DelayStrategy::ExponentialBackoff)?;
        try_assert_eq!(compute_delay(&policy, 1), 77)?;
        try_assert_eq!(compute_delay(&policy, 2), 77)?;
        try_assert_eq!(compute_delay(&policy, 10), 77)?;

        Ok(())
    }

    #[test]
    fn compute_delay_exponential_attempt_zero_returns_base()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_with(5, 100, 2, DelayStrategy::ExponentialBackoff)?;
        try_assert_eq!(compute_delay(&policy, 0), 100)?;

        Ok(())
    }

    #[test]
    fn compute_delay_exponential_attempt_u16_max_is_bounded()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_with(u16::MAX, 1, 2, DelayStrategy::ExponentialBackoff)?;
        let delay = compute_delay(&policy, u16::MAX);
        try_assert_eq!(delay, u32::MAX)?;

        Ok(())
    }

    #[test]
    fn compute_delay_is_deterministic() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_with(10, 50, 3, DelayStrategy::ExponentialBackoff)?;
        for attempt in [0u16, 1, 2, 3, 5, 10, 100] {
            let a = compute_delay(&policy, attempt);
            let b = compute_delay(&policy, attempt);
            try_assert_eq!(a, b, "delay must be deterministic for attempt {attempt}")?;
        }

        Ok(())
    }

    #[test]
    fn compute_delay_exponential_many_iterations_correct()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_with(10, 3, 2, DelayStrategy::ExponentialBackoff)?;
        try_assert_eq!(compute_delay(&policy, 7), 192)?;

        Ok(())
    }

    #[test]
    fn compute_delay_across_all_strategies() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        let none = policy_with(3, 50, 2, DelayStrategy::None)?;
        let fixed = policy_with(3, 50, 2, DelayStrategy::Fixed)?;
        let exp = policy_with(3, 50, 2, DelayStrategy::ExponentialBackoff)?;
        try_assert_eq!(compute_delay(&none, 1), 0)?;
        try_assert_eq!(compute_delay(&fixed, 1), 50)?;
        try_assert_eq!(compute_delay(&exp, 1), 50)?;
        try_assert_eq!(compute_delay(&none, 2), 0)?;
        try_assert_eq!(compute_delay(&fixed, 2), 50)?;
        try_assert_eq!(compute_delay(&exp, 2), 100)?;

        Ok(())
    }
}

mod fast_forward_cursor_bounds {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;

    const MAX_INTERVAL: u64 = u64::MAX;

    fn policy(
        max_attempts: u16,
        base_delay_ms: u64,
        exponential: bool,
    ) -> std::result::Result<EngineRetryPolicy, Box<dyn std::error::Error>> {
        Ok(EngineRetryPolicy {
            max_attempts,
            base_delay_ms,
            exponential_backoff: exponential,
        })
    }

    #[test]
    fn fast_forward_zero_count_returns_identity()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = policy(5, 0, false)?;
        let start = p.initial_cursor()?;
        let result = p.fast_forward_cursor(MAX_INTERVAL, start, 0);
        try_assert_eq!(result, Ok(start))?;
        Ok(())
    }

    #[test]
    fn fast_forward_matches_repeated_next_cursor()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = policy(10, 10, true)?;
        let start = p.initial_cursor()?;
        let count: u16 = 5;
        let fast = p.fast_forward_cursor(MAX_INTERVAL, start, count);
        let repeated = (0..count).try_fold(start, |cursor, _| {
            if cursor.exhausted {
                Ok(cursor)
            } else {
                p.next_cursor(MAX_INTERVAL, cursor)
            }
        });
        try_assert_eq!(fast, repeated)?;
        Ok(())
    }

    #[test]
    fn fast_forward_stops_at_exhaustion() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = policy(2, 10, false)?;
        let start = p.initial_cursor()?;
        let result = p.fast_forward_cursor(MAX_INTERVAL, start, 5);
        match result {
            Ok(cursor) => {
                ensure!(cursor.exhausted)?;
                try_assert_eq!(cursor.remaining, 0)?;
            }
            Err(e) => {
                let msg = format!("unexpected error: {e:?}");
                return Err(msg.to_string().into());
            }
        }
        Ok(())
    }

    #[test]
    fn fast_forward_attempt_never_exceeds_max_attempts()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = policy(3, 0, false)?;
        let start = p.initial_cursor()?;
        let result = p.fast_forward_cursor(MAX_INTERVAL, start, 100);
        match result {
            Ok(cursor) => {
                ensure!(cursor.attempt <= p.max_attempts)?;
            }
            Err(e) => {
                let msg = format!("unexpected error: {e:?}");
                return Err(msg.to_string().into());
            }
        }
        Ok(())
    }

    #[test]
    fn fast_forward_exhausted_cursor_remains_unchanged()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = policy(5, 0, false)?;
        let exhausted = RetryCursor {
            attempt: 2,
            remaining: 0,
            delay_ms: 0,
            exhausted: true,
        };
        let result = p.fast_forward_cursor(MAX_INTERVAL, exhausted, 10);
        match result {
            Ok(cursor) => {
                try_assert_eq!(cursor, exhausted)?;
            }
            Err(e) => {
                let msg = format!("unexpected error: {e:?}");
                return Err(msg.to_string().into());
            }
        }

        Ok(())
    }

    #[test]
    fn fast_forward_with_max_u16_count_is_bounded()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = policy(2, 0, false)?;
        let start = p.initial_cursor()?;
        let result = p.fast_forward_cursor(MAX_INTERVAL, start, u16::MAX);
        match result {
            Ok(cursor) => {
                ensure!(cursor.exhausted)?;
                ensure!(cursor.attempt <= p.max_attempts)?;
            }
            Err(e) => {
                let msg = format!("unexpected error: {e:?}");
                return Err(msg.to_string().into());
            }
        }
        Ok(())
    }

    #[test]
    fn fast_forward_remaining_decreases_monotonically()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = policy(10, 5, false)?;
        let start = p.initial_cursor()?;
        let mut prev_remaining = start.remaining;
        for step in 1u16..=5 {
            let result = p.fast_forward_cursor(MAX_INTERVAL, start, step);
            match result {
                Ok(cursor) => {
                    ensure!(cursor.remaining <= prev_remaining)?;
                    prev_remaining = cursor.remaining;
                }
                Err(e) => {
                    let msg = format!("unexpected error at step {step}: {e:?}");
                    return Err(msg.to_string().into());
                }
            }
        }
        Ok(())
    }

    #[test]
    fn fast_forward_never_policy_exhausts_after_one_attempt()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = EngineRetryPolicy::NEVER;
        let start = p.initial_cursor()?;
        let result = p.fast_forward_cursor(MAX_INTERVAL, start, 10);
        match result {
            Ok(cursor) => {
                ensure!(cursor.exhausted)?;
            }
            Err(e) => {
                let msg = format!("unexpected error: {e:?}");
                return Err(msg.to_string().into());
            }
        }
        Ok(())
    }

    #[test]
    fn fast_forward_with_exponential_backoff_correct_delay_progression()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = policy(5, 10, true)?;
        let start = p.initial_cursor()?;
        let result = p.fast_forward_cursor(MAX_INTERVAL, start, 2);
        match result {
            Ok(cursor) => {
                try_assert_eq!(cursor.attempt, 3)?;
                try_assert_eq!(cursor.delay_ms, 20)?;
            }
            Err(e) => {
                let msg = format!("unexpected error: {e:?}");
                return Err(msg.to_string().into());
            }
        }
        Ok(())
    }

    #[test]
    fn fast_forward_exact_count_exhausts_at_exactly_max_attempts()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = policy(4, 1, false)?;
        let start = p.initial_cursor()?;
        let result = p.fast_forward_cursor(MAX_INTERVAL, start, 3);
        match result {
            Ok(cursor) => {
                ensure!(!cursor.exhausted)?;
                try_assert_eq!(cursor.attempt, 4)?;
                try_assert_eq!(cursor.remaining, 1)?;
            }
            Err(e) => {
                let msg = format!("unexpected error: {e:?}");
                return Err(msg.to_string().into());
            }
        }
        let result2 = p.fast_forward_cursor(MAX_INTERVAL, start, 4);
        match result2 {
            Ok(cursor) => {
                ensure!(cursor.exhausted)?;
            }
            Err(e) => {
                let msg = format!("unexpected error: {e:?}");
                return Err(msg.to_string().into());
            }
        }
        Ok(())
    }
}

mod timer_wheel_documented_invariants {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;

    #[test]
    fn index_consistency_after_insert_order() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        let mut wheel = TimerWheel::new();
        let d1 = Instant::now();
        let d2 = d1 + Duration::from_millis(10);
        let d3 = d1 + Duration::from_millis(20);
        wheel
            .insert(make_run(10), d1, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(20), d2, PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(30), d3, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        try_assert_eq!(wheel.len(), 3)?;
        try_assert_eq!(
            wheel.get_entry(make_run(10)).map(|e| e.run),
            Some(make_run(10))
        )?;
        try_assert_eq!(
            wheel.get_entry(make_run(20)).map(|e| e.run),
            Some(make_run(20))
        )?;
        try_assert_eq!(
            wheel.get_entry(make_run(30)).map(|e| e.run),
            Some(make_run(30))
        )?;

        Ok(())
    }

    #[test]
    fn index_consistency_after_cancel_removes_from_both_indices()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let now = Instant::now();
        wheel
            .insert(make_run(1), now, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        try_assert_eq!(wheel.len(), 1)?;
        let cancelled = wheel.cancel(make_run(1));
        ensure!(cancelled)?;
        try_assert_eq!(wheel.len(), 0)?;
        try_assert_eq!(wheel.get_entry(make_run(1)), None)?;

        Ok(())
    }

    #[test]
    fn index_consistency_after_fire_expired_clears_both_indices()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let past = Instant::now() - Duration::from_millis(10);
        wheel
            .insert(make_run(1), past, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        let _ = wheel.fire_expired(Instant::now());
        try_assert_eq!(wheel.len(), 0)?;
        try_assert_eq!(wheel.get_entry(make_run(1)), None)?;

        Ok(())
    }

    #[test]
    fn index_consistency_cross_check_len_equals_entry_count()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let now = Instant::now();
        for i in 0u64..10 {
            let deadline = now + Duration::from_millis(i * 10);
            wheel
                .insert(make_run(100 + i), deadline, PendingTimerKind::Wait)
                .map_err(|error| format!("timer insert: {error:?}"))?;
        }
        try_assert_eq!(wheel.len(), 10)?;
        for i in 0u64..10 {
            ensure!(wheel.get_entry(make_run(100 + i)).is_some())?;
        }

        Ok(())
    }

    #[test]
    fn run_uniqueness_single_entry_per_run_id()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let now = Instant::now();
        wheel
            .insert(make_run(1), now, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(
                make_run(1),
                now + Duration::from_millis(10),
                PendingTimerKind::Ask,
            )
            .map_err(|error| format!("insert: {error:?}"))?;
        try_assert_eq!(wheel.len(), 1)?;

        Ok(())
    }

    #[test]
    fn run_uniqueness_after_replacement_old_entry_gone()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let d1 = Instant::now();
        let d2 = d1 + Duration::from_millis(10);
        wheel
            .insert(make_run(1), d1, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(1), d2, PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        try_assert_eq!(wheel.len(), 1)?;
        try_assert_eq!(wheel.get_kind(make_run(1)), Some(PendingTimerKind::Ask))?;
        try_assert_eq!(wheel.next_deadline(), Some(d2))?;

        Ok(())
    }

    #[test]
    fn run_uniqueness_distinct_runs_independent()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let now = Instant::now();
        wheel
            .insert(make_run(1), now, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(2), now, PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        try_assert_eq!(wheel.len(), 2)?;
        try_assert_eq!(wheel.get_kind(make_run(1)), Some(PendingTimerKind::Wait))?;
        try_assert_eq!(wheel.get_kind(make_run(2)), Some(PendingTimerKind::Ask))?;

        Ok(())
    }

    #[test]
    fn generation_starts_at_one_for_new_run() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        let mut wheel = TimerWheel::new();
        let now = Instant::now();
        wheel
            .insert(make_run(10), now, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        match wheel.get_entry(make_run(10)) {
            Some(entry) => try_assert_eq!(entry.generation, 1)?,
            None => {
                return Err("entry must exist after insert".into());
            }
        }

        Ok(())
    }

    #[test]
    fn generation_increases_on_replacement() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        let mut wheel = TimerWheel::new();
        let d1 = Instant::now();
        let d2 = d1 + Duration::from_millis(10);
        wheel
            .insert(make_run(1), d1, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        let gen1 = wheel.get_entry(make_run(1)).map(|e| e.generation);
        wheel
            .insert(make_run(1), d2, PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        let gen2 = wheel.get_entry(make_run(1)).map(|e| e.generation);
        match (gen1, gen2) {
            (Some(g1), Some(g2)) => ensure!(g2 > g1, "generation must increase: {g1} -> {g2}")?,
            _ => {
                return Err("generations must be retrievable".into());
            }
        }

        Ok(())
    }

    #[test]
    fn generation_monotonically_increases_over_many_replacements()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let base = Instant::now();
        let mut prev_gen: Option<u64> = None;
        for i in 0u64..10 {
            let deadline = base + Duration::from_millis(i * 10);
            wheel
                .insert(make_run(1), deadline, PendingTimerKind::Wait)
                .map_err(|error| format!("timer insert: {error:?}"))?;
            let current = wheel
                .get_entry(make_run(1))
                .map(|e| e.generation)
                .ok_or("must exist")?;
            if let Some(prev) = prev_gen {
                ensure!(
                    current > prev,
                    "generation must increase: {prev} -> {current}"
                )?;
            }
            prev_gen = Some(current);
        }

        Ok(())
    }

    #[test]
    fn generation_exhausted_error_is_publicly_accessible()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        try_assert_eq!(
            TimerWheelError::GenerationExhausted,
            TimerWheelError::GenerationExhausted
        )?;

        Ok(())
    }

    #[test]
    fn deadline_ordering_next_deadline_returns_earliest()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let now = Instant::now();
        let d1 = now + Duration::from_millis(100);
        let d2 = now + Duration::from_millis(10);
        let d3 = now + Duration::from_millis(50);
        wheel
            .insert(make_run(1), d1, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(2), d2, PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(3), d3, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        try_assert_eq!(wheel.next_deadline(), Some(d2))?;

        Ok(())
    }

    #[test]
    fn deadline_ordering_next_deadline_none_when_empty()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let wheel = TimerWheel::new();
        try_assert_eq!(wheel.next_deadline(), None)?;

        Ok(())
    }

    #[test]
    fn deadline_ordering_after_fire_expired_next_deadline_shifts()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let now = Instant::now();
        let past = now - Duration::from_millis(100);
        let d1 = now + Duration::from_millis(10);
        let d2 = now + Duration::from_millis(50);
        wheel
            .insert(make_run(1), past, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(2), d1, PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        wheel
            .insert(make_run(3), d2, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        let _ = wheel.fire_expired(now);
        try_assert_eq!(wheel.next_deadline(), Some(d1))?;

        Ok(())
    }

    #[test]
    fn deadline_ordering_insert_out_of_order_preserves_chronology()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let base = Instant::now();
        wheel
            .insert(
                make_run(1),
                base + Duration::from_millis(100),
                PendingTimerKind::Wait,
            )
            .map_err(|error| format!("insert: {error:?}"))?;
        wheel
            .insert(
                make_run(2),
                base + Duration::from_millis(10),
                PendingTimerKind::Ask,
            )
            .map_err(|error| format!("insert: {error:?}"))?;
        wheel
            .insert(
                make_run(3),
                base + Duration::from_millis(50),
                PendingTimerKind::Wait,
            )
            .map_err(|error| format!("insert: {error:?}"))?;
        try_assert_eq!(
            wheel.next_deadline(),
            Some(base + Duration::from_millis(10))
        )?;

        Ok(())
    }

    #[test]
    fn bounded_operations_len_after_each_operation()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let now = Instant::now();
        try_assert_eq!(wheel.len(), 0)?;
        wheel
            .insert(make_run(1), now, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        try_assert_eq!(wheel.len(), 1)?;
        wheel
            .insert(make_run(2), now, PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        try_assert_eq!(wheel.len(), 2)?;
        wheel.cancel(make_run(1));
        try_assert_eq!(wheel.len(), 1)?;
        let _ = wheel.fire_expired(now);
        try_assert_eq!(wheel.len(), 0)?;

        Ok(())
    }

    #[test]
    fn bounded_operations_is_empty_tracks_state()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        ensure!(wheel.is_empty())?;
        wheel
            .insert(make_run(1), Instant::now(), PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        ensure!(!wheel.is_empty())?;
        wheel.cancel(make_run(1));
        ensure!(wheel.is_empty())?;

        Ok(())
    }

    #[test]
    fn bounded_operations_get_kind_returns_none_for_missing_run()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let wheel = TimerWheel::new();
        try_assert_eq!(wheel.get_kind(make_run(99)), None)?;

        Ok(())
    }

    #[test]
    fn bounded_operations_get_kind_returns_correct_kind()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        wheel
            .insert(make_run(1), Instant::now(), PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        try_assert_eq!(wheel.get_kind(make_run(1)), Some(PendingTimerKind::Ask))?;
        wheel
            .insert(make_run(2), Instant::now(), PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        try_assert_eq!(wheel.get_kind(make_run(2)), Some(PendingTimerKind::Wait))?;

        Ok(())
    }

    #[test]
    fn bounded_operations_get_entry_returns_full_entry()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let deadline = Instant::now();
        wheel
            .insert(make_run(42), deadline, PendingTimerKind::Ask)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        let entry = wheel.get_entry(make_run(42));
        match entry {
            Some(e) => {
                try_assert_eq!(e.run, make_run(42))?;
                try_assert_eq!(e.deadline, deadline)?;
                try_assert_eq!(e.kind, PendingTimerKind::Ask)?;
                try_assert_eq!(e.generation, 1)?;
            }
            None => {
                return Err("entry must exist after insert".into());
            }
        }

        Ok(())
    }

    #[test]
    fn bounded_operations_cancel_nonexistent_returns_false()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        ensure!(!wheel.cancel(make_run(99)))?;

        Ok(())
    }

    #[test]
    fn bounded_operations_cancel_returns_true_when_entry_exists()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        wheel
            .insert(make_run(1), Instant::now(), PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        ensure!(wheel.cancel(make_run(1)))?;

        Ok(())
    }

    #[test]
    fn bounded_operations_default_is_empty() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        let wheel = TimerWheel::default();
        ensure!(wheel.is_empty())?;
        try_assert_eq!(wheel.len(), 0)?;
        try_assert_eq!(wheel.next_deadline(), None)?;

        Ok(())
    }

    #[test]
    fn bounded_operations_new_is_empty() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let wheel = TimerWheel::new();
        ensure!(wheel.is_empty())?;

        Ok(())
    }

    #[test]
    fn bounded_operations_len_invariant_matches_entry_count()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let base = Instant::now();
        for i in 0u64..20 {
            wheel
                .insert(
                    make_run(i),
                    base + Duration::from_millis(i),
                    PendingTimerKind::Wait,
                )
                .map_err(|error| format!("insert: {error:?}"))?;
        }
        try_assert_eq!(wheel.len(), 20)?;

        Ok(())
    }

    #[test]
    fn consistency_after_mixed_operations() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let base = Instant::now();
        for i in 0u64..5 {
            wheel
                .insert(
                    make_run(i),
                    base + Duration::from_millis(10),
                    PendingTimerKind::Wait,
                )
                .map_err(|error| format!("insert: {error:?}"))?;
        }
        try_assert_eq!(wheel.len(), 5)?;
        wheel.cancel(make_run(1));
        wheel.cancel(make_run(3));
        try_assert_eq!(wheel.len(), 3)?;
        wheel
            .insert(
                make_run(0),
                base + Duration::from_millis(20),
                PendingTimerKind::Ask,
            )
            .map_err(|error| format!("insert: {error:?}"))?;
        try_assert_eq!(wheel.len(), 3)?;
        let fired = wheel.fire_expired(base);
        try_assert_eq!(fired, Vec::new())?;
        try_assert_eq!(wheel.len(), 3)?;

        Ok(())
    }

    #[test]
    fn generation_uniqueness_per_run_is_preserved_after_mixed_ops()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut wheel = TimerWheel::new();
        let d1 = Instant::now();
        wheel
            .insert(make_run(1), d1, PendingTimerKind::Wait)
            .map_err(|error| format!("timer insert: {error:?}"))?;
        let gen1 = wheel.get_entry(make_run(1)).map(|e| e.generation);
        wheel
            .insert(
                make_run(1),
                d1 + Duration::from_millis(1),
                PendingTimerKind::Ask,
            )
            .map_err(|error| format!("insert: {error:?}"))?;
        let gen2 = wheel.get_entry(make_run(1)).map(|e| e.generation);
        wheel.cancel(make_run(1));
        wheel
            .insert(
                make_run(1),
                d1 + Duration::from_millis(2),
                PendingTimerKind::Wait,
            )
            .map_err(|error| format!("insert: {error:?}"))?;
        let gen3 = wheel.get_entry(make_run(1)).map(|e| e.generation);
        match (gen1, gen2, gen3) {
            (Some(g1), Some(g2), Some(g3)) => {
                ensure!(g2 > g1, "replacement must increment generation")?;
                try_assert_eq!(g3, 1, "after cancel, generation resets to 1")?;
                try_assert_eq!(wheel.len(), 1)?;
            }
            _ => return Err("all generations must exist".into()),
        }

        Ok(())
    }
}

mod retry_state_invariants {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;

    #[test]
    fn from_policy_initializes_with_current_attempt_1()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = RetryPolicy::new(5, 100, 1, DelayStrategy::Fixed)
            .map_err(|error| format!("valid: {error:?}"))?;
        let state = RetryState::from_policy(&policy);
        try_assert_eq!(state.current_attempt(), 1)?;
        try_assert_eq!(state.remaining(), 5)?;
        try_assert_eq!(state.current_delay_ms(), 0)?;
        ensure!(!state.is_exhausted())?;

        Ok(())
    }

    #[test]
    fn is_exhausted_when_remaining_is_zero() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        let policy = RetryPolicy::new(1, 0, 1, DelayStrategy::None)
            .map_err(|error| format!("valid: {error:?}"))?;
        let state = RetryState::from_policy(&policy);
        let failure = retryable_failure(ActionFailureCode::Timeout);
        let decision = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
        match decision {
            RetryDecision::Retry { state: next, .. } => {
                try_assert_eq!(next.remaining(), 0)?;
                ensure!(next.is_exhausted())?;
            }
            other => {
                let s = format!("{other:?}");
                return Err(format!("expected Retry, got {s}").into());
            }
        }

        Ok(())
    }

    #[test]
    fn is_exhausted_false_when_remaining_is_positive()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = RetryPolicy::new(3, 0, 1, DelayStrategy::None)
            .map_err(|error| format!("valid: {error:?}"))?;
        let state = RetryState::from_policy(&policy);
        ensure!(!state.is_exhausted())?;
        ensure!(state.remaining() > 0)?;

        Ok(())
    }

    #[test]
    fn encode_decode_roundtrip_from_policy_state()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = RetryPolicy::new(5, 100, 1, DelayStrategy::Fixed)
            .map_err(|error| format!("valid: {error:?}"))?;
        let state = RetryState::from_policy(&policy);
        let packed = state
            .encode()
            .map_err(|error| format!("encode must succeed: {error:?}"))?;
        let decoded = RetryState::decode(packed)
            .map_err(|error| format!("decode must succeed: {error:?}"))?;
        try_assert_eq!(decoded.current_attempt(), state.current_attempt())?;
        try_assert_eq!(decoded.remaining(), state.remaining())?;
        try_assert_eq!(decoded.current_delay_ms(), state.current_delay_ms())?;

        Ok(())
    }

    #[test]
    fn encode_decode_roundtrip_after_evaluate_retry()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = RetryPolicy::new(5, 100, 1, DelayStrategy::Fixed)
            .map_err(|error| format!("valid: {error:?}"))?;
        let state = RetryState::from_policy(&policy);
        let failure = retryable_failure(ActionFailureCode::Timeout);
        let decision = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
        match decision {
            RetryDecision::Retry {
                state: mid_state, ..
            } => {
                let packed = mid_state
                    .encode()
                    .map_err(|error| format!("encode must succeed: {error:?}"))?;
                let decoded = RetryState::decode(packed)
                    .map_err(|error| format!("decode must succeed: {error:?}"))?;
                try_assert_eq!(decoded.current_attempt(), mid_state.current_attempt())?;
                try_assert_eq!(decoded.remaining(), mid_state.remaining())?;
                try_assert_eq!(decoded.current_delay_ms(), mid_state.current_delay_ms())?;
            }
            other => {
                let s = format!("{other:?}");
                return Err(format!("expected Retry, got {s}").into());
            }
        }

        Ok(())
    }

    #[test]
    fn encode_decode_roundtrip_zero_delay_state()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = RetryPolicy::no_retry();
        let state = RetryState::from_policy(&policy);
        let packed = state
            .encode()
            .map_err(|error| format!("encode must succeed: {error:?}"))?;
        let decoded = RetryState::decode(packed)
            .map_err(|error| format!("decode must succeed: {error:?}"))?;
        try_assert_eq!(decoded.current_delay_ms(), 0)?;
        try_assert_eq!(decoded.remaining(), 1)?;

        Ok(())
    }

    #[test]
    fn decode_rejects_zero_attempt_with_nonzero_remaining()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let packed: i64 = 0x0000_0000_0000_0001;
        let result = RetryState::decode(packed);
        try_assert_eq!(result, Err(RetryPolicyError::InvalidRetryState))?;

        Ok(())
    }

    #[test]
    fn decode_rejects_negative_packed_with_zero_attempt_nonzero_remaining()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let packed: i64 = 0x0000_0001_0000_0005;
        let result = RetryState::decode(packed);
        try_assert_eq!(result, Err(RetryPolicyError::InvalidRetryState))?;

        Ok(())
    }

    #[test]
    fn retry_state_invariant_holds_current_attempt_plus_remaining_leq_max_plus_1()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let max_attempts: u16 = 5;
        let policy = RetryPolicy::new(max_attempts, 0, 1, DelayStrategy::None)
            .map_err(|error| format!("valid: {error:?}"))?;
        let state = RetryState::from_policy(&policy);
        let total = state.current_attempt().saturating_add(state.remaining());
        ensure!(total <= max_attempts.saturating_add(1))?;

        Ok(())
    }

    #[test]
    fn retry_state_invariant_holds_after_advancing()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let max_attempts: u16 = 5;
        let policy = RetryPolicy::new(max_attempts, 0, 1, DelayStrategy::None)
            .map_err(|error| format!("valid: {error:?}"))?;
        let state = RetryState::from_policy(&policy);
        let failure = retryable_failure(ActionFailureCode::Timeout);
        let decision = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
        match decision {
            RetryDecision::Retry { state: next, .. } => {
                let total = next.current_attempt().saturating_add(next.remaining());
                ensure!(total <= max_attempts.saturating_add(1))?;
            }
            other => {
                let s = format!("{other:?}");
                return Err(format!("expected Retry, got {s}").into());
            }
        }

        Ok(())
    }

    #[test]
    fn retry_state_from_policy_no_retry_has_one_attempt()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = RetryPolicy::no_retry();
        let state = RetryState::from_policy(&policy);
        try_assert_eq!(state.current_attempt(), 1)?;
        try_assert_eq!(state.remaining(), 1)?;

        Ok(())
    }

    #[test]
    fn retry_state_can_have_max_u16_remaining()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = RetryPolicy::new(u16::MAX, 10, 1, DelayStrategy::None)
            .map_err(|error| format!("valid: {error:?}"))?;
        let state = RetryState::from_policy(&policy);
        try_assert_eq!(state.remaining(), u16::MAX)?;

        Ok(())
    }

    #[test]
    fn retry_state_exhausted_state_is_detectable()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = RetryPolicy::new(1, 0, 1, DelayStrategy::None)
            .map_err(|error| format!("valid: {error:?}"))?;
        let state = RetryState::from_policy(&policy);
        let failure = retryable_failure(ActionFailureCode::Timeout);
        let decision = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
        match decision {
            RetryDecision::Retry {
                state: exhausted, ..
            } => {
                ensure!(exhausted.is_exhausted())?;
                try_assert_eq!(exhausted.remaining(), 0)?;
            }
            other => {
                let s = format!("{other:?}");
                return Err(format!("expected Retry, got {s}").into());
            }
        }

        Ok(())
    }
}

mod evaluate_retry_invariants {
    use velvet_ballistics_workspace_tests::{try_assert_eq, try_assert_ne};

    use super::*;

    fn policy_3_fixed() -> std::result::Result<RetryPolicy, Box<dyn std::error::Error>> {
        Ok(RetryPolicy::new(3, 100, 1, DelayStrategy::Fixed)
            .map_err(|error| format!("valid: {error:?}"))?)
    }

    #[test]
    fn evaluate_retry_is_deterministic() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_3_fixed()?;
        let state = RetryState::from_policy(&policy);
        let failure = retryable_failure(ActionFailureCode::Timeout);
        let d1 = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
        let d2 = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
        try_assert_eq!(d1, d2)?;

        Ok(())
    }

    #[test]
    fn evaluate_retry_decrements_remaining_and_increments_attempt()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_3_fixed()?;
        let state = RetryState::from_policy(&policy);
        let failure = retryable_failure(ActionFailureCode::Timeout);
        let decision = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
        match decision {
            RetryDecision::Retry { state, delay_ms } => {
                try_assert_eq!(state.current_attempt(), 2)?;
                try_assert_eq!(state.remaining(), 2)?;
                try_assert_eq!(delay_ms, 100)?;
            }
            other => {
                let decision_str = format!("{other:?}");
                return Err(format!("expected Retry, got {decision_str}").into());
            }
        }

        Ok(())
    }

    #[test]
    fn evaluate_retry_exhausted_when_remaining_zero_and_retryable()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy_1 = RetryPolicy::new(1, 0, 1, DelayStrategy::None)
            .map_err(|error| format!("valid: {error:?}"))?;
        let state = RetryState::from_policy(&policy_1);
        let failure = retryable_failure(ActionFailureCode::Timeout);
        let decision = evaluate_retry(&state, &policy_1, &failure, RetrySafety::Safe);
        let exhausted_state = match decision {
            RetryDecision::Retry { state, .. } => state,
            other => {
                let s = format!("{other:?}");
                return Err(format!("expected Retry, got {s}").into());
            }
        };
        try_assert_eq!(exhausted_state.remaining(), 0)?;
        let decision2 = evaluate_retry(&exhausted_state, &policy_1, &failure, RetrySafety::Safe);
        try_assert_eq!(decision2, RetryDecision::Exhausted { max_attempts: 1 })?;

        Ok(())
    }

    #[test]
    fn evaluate_retry_not_retriable_when_unsafe_safety()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_3_fixed()?;
        let state = RetryState::from_policy(&policy);
        let failure = retryable_failure(ActionFailureCode::Timeout);
        let decision = evaluate_retry(&state, &policy, &failure, RetrySafety::Unsafe);
        try_assert_eq!(decision, RetryDecision::NotRetriable)?;

        Ok(())
    }

    #[test]
    fn evaluate_retry_not_retriable_when_non_retryable_failure()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_3_fixed()?;
        let state = RetryState::from_policy(&policy);
        let failure = non_retryable_failure(ActionFailureCode::PermissionDenied);
        let decision = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
        try_assert_eq!(decision, RetryDecision::NotRetriable)?;

        Ok(())
    }

    #[test]
    fn evaluate_retry_full_cycle_three_attempts_then_exhaustion()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = policy_3_fixed()?;
        let failure = retryable_failure(ActionFailureCode::Timeout);

        let state1 = RetryState::from_policy(&policy);
        let d1 = evaluate_retry(&state1, &policy, &failure, RetrySafety::Safe);
        let (next_state, _) = match d1 {
            RetryDecision::Retry { state, delay_ms } => (state, delay_ms),
            other => {
                let s = format!("{other:?}");
                return Err(format!("expected Retry on attempt 1, got {s}").into());
            }
        };
        try_assert_eq!(next_state.current_attempt(), 2)?;
        try_assert_eq!(next_state.remaining(), 2)?;

        let d2 = evaluate_retry(&next_state, &policy, &failure, RetrySafety::Safe);
        let (next_state2, _) = match d2 {
            RetryDecision::Retry { state, delay_ms } => (state, delay_ms),
            other => {
                let s = format!("{other:?}");
                return Err(format!("expected Retry on attempt 2, got {s}").into());
            }
        };
        try_assert_eq!(next_state2.current_attempt(), 3)?;
        try_assert_eq!(next_state2.remaining(), 1)?;

        let d3 = evaluate_retry(&next_state2, &policy, &failure, RetrySafety::Safe);
        let next_state3 = match d3 {
            RetryDecision::Retry { state, .. } => state,
            other => {
                let s = format!("{other:?}");
                return Err(format!("expected Retry on attempt 3, got {s}").into());
            }
        };
        try_assert_eq!(next_state3.remaining(), 0)?;

        let d4 = evaluate_retry(&next_state3, &policy, &failure, RetrySafety::Safe);
        try_assert_eq!(d4, RetryDecision::Exhausted { max_attempts: 3 })?;

        Ok(())
    }

    #[test]
    fn evaluate_retry_no_retry_policy_exhausts_after_first_failure()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = RetryPolicy::no_retry();
        let state = RetryState::from_policy(&policy);
        let failure = retryable_failure(ActionFailureCode::Timeout);
        let d1 = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
        let next = match d1 {
            RetryDecision::Retry { state, .. } => state,
            other => {
                let s = format!("{other:?}");
                return Err(format!("expected Retry on first attempt, got {s}").into());
            }
        };
        try_assert_eq!(next.remaining(), 0)?;
        let d2 = evaluate_retry(&next, &policy, &failure, RetrySafety::Safe);
        try_assert_eq!(d2, RetryDecision::Exhausted { max_attempts: 1 })?;

        Ok(())
    }

    #[test]
    fn evaluate_retry_exponential_backoff_delays_increase()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = RetryPolicy::new(4, 100, 2, DelayStrategy::ExponentialBackoff)
            .map_err(|error| format!("valid: {error:?}"))?;
        let state = RetryState::from_policy(&policy);
        let failure = retryable_failure(ActionFailureCode::ExternalUnavailable);

        let d1 = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
        let s1 = match d1 {
            RetryDecision::Retry { state, delay_ms } => {
                try_assert_eq!(delay_ms, 100)?;
                state
            }
            other => {
                let s = format!("{other:?}");
                return Err(format!("expected Retry, got {s}").into());
            }
        };

        let d2 = evaluate_retry(&s1, &policy, &failure, RetrySafety::Safe);
        match d2 {
            RetryDecision::Retry { delay_ms, .. } => {
                try_assert_eq!(delay_ms, 200)?;
            }
            other => {
                let s = format!("{other:?}");
                return Err(format!("expected Retry, got {s}").into());
            }
        }

        Ok(())
    }

    #[test]
    fn evaluate_retry_different_policies_produce_different_decisions()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p1 = RetryPolicy::new(3, 10, 1, DelayStrategy::Fixed)
            .map_err(|error| format!("valid: {error:?}"))?;
        let p2 = RetryPolicy::new(3, 20, 1, DelayStrategy::Fixed)
            .map_err(|error| format!("valid: {error:?}"))?;
        let state = RetryState::from_policy(&p1);
        let failure = retryable_failure(ActionFailureCode::Timeout);
        let d1 = evaluate_retry(&state, &p1, &failure, RetrySafety::Safe);
        let d2 = evaluate_retry(&state, &p2, &failure, RetrySafety::Safe);
        try_assert_ne!(d1, d2)?;

        Ok(())
    }
}

mod is_failure_retriable_purity {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;

    #[test]
    fn safe_retryable_is_retriable() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let f = retryable_failure(ActionFailureCode::Timeout);
        ensure!(is_failure_retriable(&f, RetrySafety::Safe))?;

        Ok(())
    }

    #[test]
    fn safe_non_retryable_is_not_retriable() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        let f = non_retryable_failure(ActionFailureCode::Rejected);
        ensure!(!is_failure_retriable(&f, RetrySafety::Safe))?;

        Ok(())
    }

    #[test]
    fn unsafe_always_returns_false_regardless_of_flag()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let f = retryable_failure(ActionFailureCode::Timeout);
        ensure!(!is_failure_retriable(&f, RetrySafety::Unsafe))?;

        Ok(())
    }

    #[test]
    fn unsafe_non_retryable_also_returns_false()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let f = non_retryable_failure(ActionFailureCode::PermissionDenied);
        ensure!(!is_failure_retriable(&f, RetrySafety::Unsafe))?;

        Ok(())
    }

    #[test]
    fn key_required_retryable_is_retriable() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        let f = retryable_failure(ActionFailureCode::RateLimited);
        ensure!(is_failure_retriable(&f, RetrySafety::KeyRequired))?;

        Ok(())
    }

    #[test]
    fn key_required_non_retryable_is_not_retriable()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let f = non_retryable_failure(ActionFailureCode::InvalidInput);
        ensure!(!is_failure_retriable(&f, RetrySafety::KeyRequired))?;

        Ok(())
    }

    #[test]
    fn all_retryable_codes_are_retriable_with_safe()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let codes = [
            ActionFailureCode::Timeout,
            ActionFailureCode::RateLimited,
            ActionFailureCode::ResourceExhausted,
            ActionFailureCode::ExternalUnavailable,
            ActionFailureCode::Conflict,
        ];
        for &code in &codes {
            let f = retryable_failure(code);
            let reason = format!("code {code:?} should be retriable with safe");
            ensure!(is_failure_retriable(&f, RetrySafety::Safe), "{reason}")?;
        }

        Ok(())
    }

    #[test]
    fn all_non_retryable_codes_are_not_retriable()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let codes = [
            ActionFailureCode::Rejected,
            ActionFailureCode::InvalidInput,
            ActionFailureCode::PermissionDenied,
            ActionFailureCode::Unknown,
        ];
        for &code in &codes {
            let f = non_retryable_failure(code);
            let reason = format!("code {code:?} should NOT be retriable with safe");
            ensure!(!is_failure_retriable(&f, RetrySafety::Safe), "{reason}")?;
        }

        Ok(())
    }

    #[test]
    fn is_failure_retriable_is_deterministic() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        let f = retryable_failure(ActionFailureCode::Timeout);
        let a = is_failure_retriable(&f, RetrySafety::Safe);
        let b = is_failure_retriable(&f, RetrySafety::Safe);
        try_assert_eq!(a, b)?;

        Ok(())
    }
}

mod retry_policy_construction {
    use velvet_ballistics_workspace_tests::{try_assert_eq, try_assert_ne};

    use super::*;

    #[test]
    fn retry_policy_new_succeeds_with_valid_params()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let result = RetryPolicy::new(3, 100, 2, DelayStrategy::ExponentialBackoff);
        match result {
            Ok(policy) => {
                try_assert_eq!(policy.max_attempts(), 3)?;
                try_assert_eq!(policy.delay_ms(), 100)?;
                try_assert_eq!(policy.backoff_multiplier(), 2)?;
                try_assert_eq!(policy.strategy(), DelayStrategy::ExponentialBackoff)?;
            }
            Err(e) => {
                let msg = format!("expected Ok, got {e:?}");
                return Err(msg.to_string().into());
            }
        }

        Ok(())
    }

    #[test]
    fn retry_policy_new_rejects_zero_max_attempts()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let result = RetryPolicy::new(0, 100, 2, DelayStrategy::Fixed);
        try_assert_eq!(result, Err(RetryPolicyError::ZeroMaxAttempts))?;

        Ok(())
    }

    #[test]
    fn retry_policy_new_rejects_zero_backoff_multiplier()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let result = RetryPolicy::new(3, 100, 0, DelayStrategy::Fixed);
        try_assert_eq!(result, Err(RetryPolicyError::ZeroBackoffMultiplier))?;

        Ok(())
    }

    #[test]
    fn retry_policy_no_retry_has_single_attempt_and_zero_delay()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = RetryPolicy::no_retry();
        try_assert_eq!(policy.max_attempts(), 1)?;
        try_assert_eq!(policy.delay_ms(), 0)?;
        try_assert_eq!(policy.strategy(), DelayStrategy::None)?;

        Ok(())
    }

    #[test]
    fn retry_policy_default_is_three_attempts_100ms_fixed()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = RetryPolicy::default();
        try_assert_eq!(policy.max_attempts(), 3)?;
        try_assert_eq!(policy.delay_ms(), 100)?;
        try_assert_eq!(policy.strategy(), DelayStrategy::Fixed)?;

        Ok(())
    }

    #[test]
    fn retry_policy_default_policy_matches_trait_default()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let trait_default = RetryPolicy::default();
        let method_default = RetryPolicy::default_policy();
        try_assert_eq!(trait_default, method_default)?;

        Ok(())
    }

    #[test]
    fn retry_policy_supports_max_u16_attempts()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let result = RetryPolicy::new(u16::MAX, 10, 1, DelayStrategy::None);
        match result {
            Ok(policy) => {
                try_assert_eq!(policy.max_attempts(), u16::MAX)?;
            }
            Err(e) => {
                let msg = format!("expected Ok, got {e:?}");
                return Err(msg.to_string().into());
            }
        }

        Ok(())
    }

    #[test]
    fn retry_policy_with_none_strategy_and_zero_delay()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let result = RetryPolicy::new(5, 0, 1, DelayStrategy::None);
        match result {
            Ok(policy) => {
                try_assert_eq!(policy.strategy(), DelayStrategy::None)?;
                try_assert_eq!(policy.delay_ms(), 0)?;
            }
            Err(e) => {
                let msg = format!("expected Ok, got {e:?}");
                return Err(msg.to_string().into());
            }
        }

        Ok(())
    }

    #[test]
    fn retry_policy_delay_strategy_variants_are_distinct()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        try_assert_ne!(DelayStrategy::None, DelayStrategy::Fixed)?;
        try_assert_ne!(DelayStrategy::Fixed, DelayStrategy::ExponentialBackoff)?;
        try_assert_ne!(DelayStrategy::None, DelayStrategy::ExponentialBackoff)?;

        Ok(())
    }
}

mod exhaustion_error_invariants {
    use velvet_ballistics_workspace_tests::{try_assert_eq, try_assert_ne};

    use super::*;

    #[test]
    fn exhaustion_error_produces_repeat_exhausted_with_correct_max()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let error = exhaustion_error(5);
        try_assert_eq!(error, CoreError::RepeatExhausted { max: 5 })?;

        Ok(())
    }

    #[test]
    fn exhaustion_error_with_max_u16_produces_correct_value()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let error = exhaustion_error(u16::MAX);
        try_assert_eq!(error, CoreError::RepeatExhausted { max: u16::MAX })?;

        Ok(())
    }

    #[test]
    fn exhaustion_error_with_one_produces_correct_value()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let error = exhaustion_error(1);
        try_assert_eq!(error, CoreError::RepeatExhausted { max: 1 })?;

        Ok(())
    }

    #[test]
    fn exhaustion_error_different_max_values_are_not_equal()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let e1 = exhaustion_error(3);
        let e2 = exhaustion_error(5);
        try_assert_ne!(e1, e2)?;

        Ok(())
    }
}

mod retry_policy_limits_validation {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq, try_assert_ne};

    use super::*;

    #[test]
    fn validate_against_rejects_zero_max_attempts()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = EngineRetryPolicy {
            max_attempts: 0,
            base_delay_ms: 0,
            exponential_backoff: false,
        };
        let limits = RetryPolicyLimits {
            max_attempts: u16::MAX,
            max_interval_ms: u64::MAX,
        };
        try_assert_eq!(
            p.validate_against(limits),
            Err(RetryPolicyMathError::ZeroMaxAttempts)
        )?;

        Ok(())
    }

    #[test]
    fn validate_against_rejects_exceeded_attempts()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = EngineRetryPolicy {
            max_attempts: 10,
            base_delay_ms: 0,
            exponential_backoff: false,
        };
        let limits = RetryPolicyLimits {
            max_attempts: 5,
            max_interval_ms: u64::MAX,
        };
        try_assert_eq!(
            p.validate_against(limits),
            Err(RetryPolicyMathError::MaxAttemptsExceeded)
        )?;

        Ok(())
    }

    #[test]
    fn validate_against_rejects_exceeded_base_delay()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = EngineRetryPolicy {
            max_attempts: 3,
            base_delay_ms: 500,
            exponential_backoff: false,
        };
        let limits = RetryPolicyLimits {
            max_attempts: u16::MAX,
            max_interval_ms: 100,
        };
        try_assert_eq!(
            p.validate_against(limits),
            Err(RetryPolicyMathError::BaseDelayExceeded)
        )?;

        Ok(())
    }

    #[test]
    fn validate_against_accepts_valid_policy() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        let p = EngineRetryPolicy {
            max_attempts: 3,
            base_delay_ms: 100,
            exponential_backoff: false,
        };
        let limits = RetryPolicyLimits {
            max_attempts: 3,
            max_interval_ms: 100,
        };
        try_assert_eq!(p.validate_against(limits), Ok(p))?;

        Ok(())
    }

    #[test]
    fn delay_for_attempt_rejects_zero_attempt()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = EngineRetryPolicy::DEFAULT;
        try_assert_eq!(
            p.delay_for_attempt(u64::MAX, 0),
            Err(RetryPolicyMathError::ZeroAttempt)
        )?;

        Ok(())
    }

    #[test]
    fn delay_for_attempt_rejects_attempt_exceeding_max()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = EngineRetryPolicy {
            max_attempts: 3,
            base_delay_ms: 10,
            exponential_backoff: false,
        };
        try_assert_eq!(
            p.delay_for_attempt(u64::MAX, 4),
            Err(RetryPolicyMathError::AttemptExceeded)
        )?;

        Ok(())
    }

    #[test]
    fn delay_for_attempt_returns_base_for_non_exponential()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = EngineRetryPolicy {
            max_attempts: 3,
            base_delay_ms: 42,
            exponential_backoff: false,
        };
        try_assert_eq!(p.delay_for_attempt(100, 1), Ok(42))?;
        try_assert_eq!(p.delay_for_attempt(100, 2), Ok(42))?;
        try_assert_eq!(p.delay_for_attempt(100, 3), Ok(42))?;

        Ok(())
    }

    #[test]
    fn delay_for_attempt_clamps_to_max_interval()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = EngineRetryPolicy {
            max_attempts: 3,
            base_delay_ms: 200,
            exponential_backoff: false,
        };
        try_assert_eq!(p.delay_for_attempt(100, 1), Ok(100))?;

        Ok(())
    }

    #[test]
    fn initial_cursor_starts_at_attempt_1_with_full_remaining()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = EngineRetryPolicy {
            max_attempts: 7,
            base_delay_ms: 0,
            exponential_backoff: false,
        };
        let cursor = p.initial_cursor()?;
        try_assert_eq!(cursor.attempt, 1)?;
        try_assert_eq!(cursor.remaining, 7)?;
        try_assert_eq!(cursor.delay_ms, 0)?;
        ensure!(!cursor.exhausted)?;
        Ok(())
    }

    #[test]
    fn initial_cursor_never_policy_is_not_exhausted()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let cursor = EngineRetryPolicy::NEVER.initial_cursor()?;
        try_assert_eq!(cursor.attempt, 1)?;
        try_assert_eq!(cursor.remaining, 1)?;
        ensure!(!cursor.exhausted)?;
        Ok(())
    }

    #[test]
    fn next_cursor_validates_remaining_and_attempt()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = EngineRetryPolicy {
            max_attempts: 3,
            base_delay_ms: 0,
            exponential_backoff: false,
        };
        let bad_cursor = RetryCursor {
            attempt: 1,
            remaining: 100,
            delay_ms: 0,
            exhausted: false,
        };
        try_assert_eq!(
            p.next_cursor(u64::MAX, bad_cursor),
            Err(RetryPolicyMathError::RemainingExceeded)
        )?;

        Ok(())
    }

    #[test]
    fn next_cursor_validates_delay_against_max_interval()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let p = EngineRetryPolicy::NEVER;
        let cursor = RetryCursor {
            attempt: 1,
            remaining: 1,
            delay_ms: 1000,
            exhausted: false,
        };
        try_assert_eq!(
            p.next_cursor(100, cursor),
            Err(RetryPolicyMathError::CursorDelayExceeded)
        )?;

        Ok(())
    }

    #[test]
    fn retry_policy_math_error_variants_are_distinct()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        try_assert_ne!(
            RetryPolicyMathError::ZeroMaxAttempts,
            RetryPolicyMathError::MaxAttemptsExceeded
        )?;
        try_assert_ne!(
            RetryPolicyMathError::MaxAttemptsExceeded,
            RetryPolicyMathError::BaseDelayExceeded
        )?;
        try_assert_ne!(
            RetryPolicyMathError::BaseDelayExceeded,
            RetryPolicyMathError::ZeroAttempt
        )?;
        try_assert_ne!(
            RetryPolicyMathError::ZeroAttempt,
            RetryPolicyMathError::AttemptExceeded
        )?;

        Ok(())
    }
}

mod value_semantics {
    use velvet_ballistics_workspace_tests::{try_assert_eq, try_assert_ne};

    use super::*;

    #[test]
    fn delay_strategy_none_equals_none() -> std::result::Result<(), Box<dyn std::error::Error>> {
        try_assert_eq!(DelayStrategy::None, DelayStrategy::None)?;

        Ok(())
    }

    #[test]
    fn delay_strategy_fixed_equals_fixed() -> std::result::Result<(), Box<dyn std::error::Error>> {
        try_assert_eq!(DelayStrategy::Fixed, DelayStrategy::Fixed)?;

        Ok(())
    }

    #[test]
    fn delay_strategy_exponential_equals_exponential()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        try_assert_eq!(
            DelayStrategy::ExponentialBackoff,
            DelayStrategy::ExponentialBackoff
        )?;

        Ok(())
    }

    #[test]
    fn retry_policy_error_zero_max_attempts_equals_itself()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        try_assert_eq!(
            RetryPolicyError::ZeroMaxAttempts,
            RetryPolicyError::ZeroMaxAttempts
        )?;

        Ok(())
    }

    #[test]
    fn retry_policy_error_zero_backoff_equals_itself()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        try_assert_eq!(
            RetryPolicyError::ZeroBackoffMultiplier,
            RetryPolicyError::ZeroBackoffMultiplier
        )?;

        Ok(())
    }

    #[test]
    fn retry_policy_error_invalid_retry_state_equals_itself()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        try_assert_eq!(
            RetryPolicyError::InvalidRetryState,
            RetryPolicyError::InvalidRetryState
        )?;

        Ok(())
    }

    #[test]
    fn retry_policy_error_not_retriable_equals_itself()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        try_assert_eq!(
            RetryPolicyError::NotRetriable,
            RetryPolicyError::NotRetriable
        )?;

        Ok(())
    }

    #[test]
    fn retry_decision_retry_equality() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let policy = RetryPolicy::new(3, 50, 1, DelayStrategy::Fixed)
            .map_err(|error| format!("valid: {error:?}"))?;
        let state = RetryState::from_policy(&policy);
        let failure = retryable_failure(ActionFailureCode::Timeout);
        let decision = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
        match decision {
            RetryDecision::Retry {
                state: _s,
                delay_ms: d,
            } => {
                let d2 = RetryDecision::Retry {
                    state: _s,
                    delay_ms: d,
                };
                try_assert_eq!(
                    RetryDecision::Retry {
                        state: _s,
                        delay_ms: d
                    },
                    d2
                )?;
            }
            other => {
                let s = format!("{other:?}");
                return Err(format!("expected Retry, got {s}").into());
            }
        }

        Ok(())
    }

    #[test]
    fn retry_decision_exhausted_equality() -> std::result::Result<(), Box<dyn std::error::Error>> {
        try_assert_eq!(
            RetryDecision::Exhausted { max_attempts: 3 },
            RetryDecision::Exhausted { max_attempts: 3 }
        )?;

        Ok(())
    }

    #[test]
    fn retry_decision_not_retriable_equality() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        try_assert_eq!(RetryDecision::NotRetriable, RetryDecision::NotRetriable)?;

        Ok(())
    }

    #[test]
    fn timer_wheel_error_generation_exhausted_equals_itself()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        try_assert_eq!(
            TimerWheelError::GenerationExhausted,
            TimerWheelError::GenerationExhausted
        )?;

        Ok(())
    }

    #[test]
    fn timer_entry_equality_same_fields() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let now = Instant::now();
        let a = TimerEntry {
            run: make_run(1),
            generation: 5,
            deadline: now,
            kind: PendingTimerKind::Wait,
        };
        let b = TimerEntry {
            run: make_run(1),
            generation: 5,
            deadline: now,
            kind: PendingTimerKind::Wait,
        };
        try_assert_eq!(a, b)?;

        Ok(())
    }

    #[test]
    fn timer_entry_inequality_different_generation()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let now = Instant::now();
        let a = TimerEntry {
            run: make_run(1),
            generation: 5,
            deadline: now,
            kind: PendingTimerKind::Wait,
        };
        let b = TimerEntry {
            run: make_run(1),
            generation: 6,
            deadline: now,
            kind: PendingTimerKind::Wait,
        };
        try_assert_ne!(a, b)?;

        Ok(())
    }

    #[test]
    fn timer_entry_inequality_different_kind() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        let now = Instant::now();
        let a = TimerEntry {
            run: make_run(1),
            generation: 1,
            deadline: now,
            kind: PendingTimerKind::Wait,
        };
        let b = TimerEntry {
            run: make_run(1),
            generation: 1,
            deadline: now,
            kind: PendingTimerKind::Ask,
        };
        try_assert_ne!(a, b)?;

        Ok(())
    }

    #[test]
    fn pending_timer_kind_wait_equals_wait() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        try_assert_eq!(PendingTimerKind::Wait, PendingTimerKind::Wait)?;

        Ok(())
    }

    #[test]
    fn pending_timer_kind_ask_equals_ask() -> std::result::Result<(), Box<dyn std::error::Error>> {
        try_assert_eq!(PendingTimerKind::Ask, PendingTimerKind::Ask)?;

        Ok(())
    }

    #[test]
    fn pending_timer_kind_wait_not_equal_ask() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        try_assert_ne!(PendingTimerKind::Wait, PendingTimerKind::Ask)?;

        Ok(())
    }
}
