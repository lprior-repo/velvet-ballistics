#![forbid(unsafe_code)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::get_first,
    clippy::indexing_slicing
)]

use std::mem::size_of;
use vb_runtime::shard::types::{
    MAX_COMMAND_QUEUE_CAPACITY, PendingTimer, PendingTimerKind, ShardCommand, ShardConfig,
    TimerDeadline, TimerDuration, TimerKind, TimerTick, is_valid_command_queue_capacity,
};

#[test]
fn pending_timer_kind_has_two_known_variants() {
    let wait = PendingTimerKind::Wait;
    let ask = PendingTimerKind::Ask;
    assert_ne!(wait, ask);
}

#[test]
fn pending_timer_implements_copy_and_eq() {
    let t1 = PendingTimer {
        step: vb_core::ids::StepIdx::ZERO,
        kind: PendingTimerKind::Wait,
        generation: 1,
        deadline: std::time::Instant::now(),
    };
    let t2 = t1;
    assert_eq!(t1, t2);
}

#[test]
fn pending_timer_kind_discriminants_are_distinct() {
    assert_ne!(PendingTimerKind::Wait, PendingTimerKind::Ask);
    assert_eq!(PendingTimerKind::Wait, PendingTimerKind::Wait);
    assert_eq!(PendingTimerKind::Ask, PendingTimerKind::Ask);
}

#[test]
fn shard_command_timer_fired_variant_is_constructable() -> proptest::test_runner::TestCaseResult {
    let cmd = ShardCommand::TimerFired {
        run: vb_core::ids::RunId::new(1),
        generation: 1,
        deadline: std::time::Instant::now(),
        kind: PendingTimerKind::Wait,
    };
    match cmd {
        ShardCommand::TimerFired {
            run,
            generation,
            kind,
            ..
        } => {
            proptest::prop_assert_eq!(run, vb_core::ids::RunId::new(1));
            proptest::prop_assert_eq!(generation, 1);
            proptest::prop_assert_eq!(kind, PendingTimerKind::Wait);
        }
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "expected TimerFired variant",
            ));
        }
    }
    Ok(())
}

#[test]
fn is_valid_command_queue_capacity_accepts_positive_values() {
    assert!(is_valid_command_queue_capacity(1));
    assert!(is_valid_command_queue_capacity(1024));
    assert!(is_valid_command_queue_capacity(MAX_COMMAND_QUEUE_CAPACITY));
}

#[test]
fn is_valid_command_queue_capacity_rejects_zero() {
    assert!(!is_valid_command_queue_capacity(0));
}

#[test]
fn is_valid_command_queue_capacity_rejects_exceeding_max() {
    assert!(!is_valid_command_queue_capacity(
        MAX_COMMAND_QUEUE_CAPACITY.saturating_add(1)
    ));
}

#[test]
fn shard_config_default_has_valid_command_queue_capacity() {
    let config = ShardConfig::default();
    assert!(is_valid_command_queue_capacity(
        config.command_queue_capacity
    ));
    assert!(config.command_queue_capacity > 0);
    assert!(config.command_queue_capacity <= MAX_COMMAND_QUEUE_CAPACITY);
}

#[test]
fn pending_timer_size_is_reasonable() {
    let size = size_of::<PendingTimer>();
    assert!(size <= 128, "PendingTimer size {size} exceeds budget");
}

#[test]
fn pending_timer_kind_is_small_copy_type() {
    let size = size_of::<PendingTimerKind>();
    assert!(size <= 8, "PendingTimerKind size {size} exceeds budget");
}

#[test]
fn shard_command_size_is_reasonable() {
    let size = size_of::<ShardCommand>();
    assert!(size <= 1024, "ShardCommand size {size} exceeds budget");
}

const _MAX_CAPACITY_CHECK: () = {
    assert!(MAX_COMMAND_QUEUE_CAPACITY > 0);
};

#[test]
fn max_command_queue_capacity_is_positive() {
    assert_eq!(
        std::num::NonZeroUsize::new(MAX_COMMAND_QUEUE_CAPACITY).map(std::num::NonZeroUsize::get),
        Some(65_536)
    );
}

#[test]
fn max_command_queue_capacity_is_reasonable() {
    assert_eq!(MAX_COMMAND_QUEUE_CAPACITY, 65536);
}

#[test]
fn timer_tick_is_small_copy_type() {
    let size = size_of::<TimerTick>();
    assert_eq!(size, 8, "TimerTick size {size} should be 8 (u64)");
}

#[test]
fn timer_duration_is_small_copy_type() {
    let size = size_of::<TimerDuration>();
    assert_eq!(size, 8, "TimerDuration size {size} should be 8 (u64)");
}

#[test]
fn timer_deadline_is_small_copy_type() {
    let size = size_of::<TimerDeadline>();
    assert_eq!(size, 8, "TimerDeadline size {size} should be 8 (u64)");
}

#[test]
fn timer_kind_is_small_copy_type() {
    let size = size_of::<TimerKind>();
    assert!(size <= 16, "TimerKind size {size} exceeds budget");
}

#[test]
fn timer_kind_has_two_known_variants() {
    let retry = TimerKind::Retry;
    let delayed = TimerKind::DelayedAction(vb_core::ids::ActionId::new(1));
    assert_ne!(retry, delayed);
}

#[test]
fn timer_tick_implements_eq_and_copy() {
    let t1 = TimerTick::new(42);
    let t2 = t1;
    assert_eq!(t1, t2);
}

#[test]
fn timer_duration_implements_eq_and_copy() {
    let d1 = TimerDuration::new(10);
    let d2 = d1;
    assert_eq!(d1, d2);
}

#[test]
fn timer_deadline_implements_eq_and_copy() {
    let dl1 = TimerDeadline::new(30);
    let dl2 = dl1;
    assert_eq!(dl1, dl2);
}

#[test]
fn timer_tick_implements_ord() {
    assert!(TimerTick::new(1) < TimerTick::new(2));
    assert!(TimerTick::new(10) > TimerTick::new(5));
}

#[test]
fn timer_duration_implements_ord() {
    assert!(TimerDuration::new(1) < TimerDuration::new(2));
}

#[test]
fn timer_deadline_implements_ord() {
    assert!(TimerDeadline::new(1) < TimerDeadline::new(2));
}
