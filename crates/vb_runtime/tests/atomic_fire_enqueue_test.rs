#![forbid(unsafe_code)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::get_first,
    clippy::indexing_slicing
)]

use std::time::{Duration, Instant};
use vb_core::ids::{RunId, StepIdx};
use vb_runtime::shard::timer_wheel::TimerWheel;
use vb_runtime::shard::types::{PendingTimer, PendingTimerKind};

fn run(id: u64) -> RunId {
    RunId::new(id)
}

#[test]
fn fire_removes_timer_from_both_indices() {
    let mut wheel = TimerWheel::new();
    let past = Instant::now() - Duration::from_millis(50);

    assert_eq!(wheel.insert(run(1), past, PendingTimerKind::Wait), Ok(()));
    assert_eq!(wheel.insert(run(2), past, PendingTimerKind::Ask), Ok(()));
    assert_eq!(wheel.len(), 2);

    let fired = wheel.fire_expired(Instant::now());
    assert_eq!(fired.len(), 2);

    assert!(wheel.is_empty());
    assert!(wheel.get_entry(run(1)).is_none());
    assert!(wheel.get_entry(run(2)).is_none());
    assert!(wheel.get_kind(run(1)).is_none());
    assert!(wheel.get_kind(run(2)).is_none());
}

#[test]
fn fire_only_removes_expired_timers_not_future_ones() {
    let mut wheel = TimerWheel::new();
    let now = Instant::now();
    let past = now - Duration::from_millis(100);
    let future = now + Duration::from_secs(10);

    assert_eq!(wheel.insert(run(1), past, PendingTimerKind::Wait), Ok(()));
    assert_eq!(wheel.insert(run(2), future, PendingTimerKind::Ask), Ok(()));
    assert_eq!(wheel.len(), 2);

    let fired = wheel.fire_expired(now);
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].run, run(1));

    assert!(!wheel.is_empty());
    assert_eq!(wheel.len(), 1);
    assert!(wheel.get_entry(run(2)).is_some());
    assert!(wheel.get_entry(run(1)).is_none());
}

#[test]
fn cancel_before_fire_preserves_other_timers() {
    let mut wheel = TimerWheel::new();
    let past = Instant::now() - Duration::from_millis(50);

    assert_eq!(wheel.insert(run(1), past, PendingTimerKind::Wait), Ok(()));
    assert_eq!(wheel.insert(run(2), past, PendingTimerKind::Ask), Ok(()));

    assert!(wheel.cancel(run(1)));

    let fired = wheel.fire_expired(Instant::now());
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].run, run(2));

    assert!(wheel.is_empty());
}

#[test]
fn matches_authority_gate_prevents_fire_on_stale_generation() {
    let timer = PendingTimer {
        step: StepIdx::ZERO,
        kind: PendingTimerKind::Wait,
        generation: 5,
        deadline: Instant::now(),
    };

    assert!(!timer.matches_authority(4, timer.deadline, PendingTimerKind::Wait));

    assert!(timer.matches_authority(5, timer.deadline, PendingTimerKind::Wait));
}

#[test]
fn replaced_timer_fires_only_latest_entry() {
    let mut wheel = TimerWheel::new();
    let past = Instant::now() - Duration::from_millis(200);
    let future = Instant::now() + Duration::from_millis(200);

    assert_eq!(wheel.insert(run(1), past, PendingTimerKind::Wait), Ok(()));
    assert_eq!(wheel.insert(run(1), future, PendingTimerKind::Ask), Ok(()));

    let fired = wheel.fire_expired(Instant::now());
    assert_eq!(fired.len(), 0);
    assert_eq!(wheel.len(), 1);
    assert_eq!(
        wheel.get_entry(run(1)).map(|e| e.kind),
        Some(PendingTimerKind::Ask)
    );
}

#[test]
fn canceled_timer_does_not_appear_in_fire_results() {
    let mut wheel = TimerWheel::new();
    let past = Instant::now() - Duration::from_millis(100);

    assert_eq!(wheel.insert(run(1), past, PendingTimerKind::Wait), Ok(()));
    assert_eq!(wheel.insert(run(2), past, PendingTimerKind::Ask), Ok(()));
    assert_eq!(wheel.insert(run(3), past, PendingTimerKind::Wait), Ok(()));

    assert!(wheel.cancel(run(2)));

    let fired = wheel.fire_expired(Instant::now());
    assert_eq!(fired.len(), 2);
    let runs: Vec<u64> = fired.iter().map(|e| e.run.get()).collect();
    assert!(runs.contains(&1));
    assert!(runs.contains(&3));
    assert!(!runs.contains(&2));
}

#[test]
fn successive_fires_at_increasing_clock_times_work_correctly() {
    let mut wheel = TimerWheel::new();
    let base = Instant::now();
    let d1 = base + Duration::from_millis(10);
    let d2 = base + Duration::from_millis(20);
    let d3 = base + Duration::from_millis(30);

    assert_eq!(wheel.insert(run(1), d1, PendingTimerKind::Wait), Ok(()));
    assert_eq!(wheel.insert(run(2), d2, PendingTimerKind::Ask), Ok(()));
    assert_eq!(wheel.insert(run(3), d3, PendingTimerKind::Wait), Ok(()));

    let f1 = wheel.fire_expired(d1);
    assert_eq!(f1.len(), 1);
    assert_eq!(f1[0].run, run(1));

    let f2 = wheel.fire_expired(d2);
    assert_eq!(f2.len(), 1);
    assert_eq!(f2[0].run, run(2));

    let f3 = wheel.fire_expired(d3);
    assert_eq!(f3.len(), 1);
    assert_eq!(f3[0].run, run(3));
    assert!(wheel.is_empty());
}
