#![forbid(unsafe_code)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::get_first,
    clippy::indexing_slicing
)]

use std::time::{Duration, Instant};
use vb_core::ids::RunId;
use vb_runtime::shard::timer_wheel::TimerWheel;
use vb_runtime::shard::types::PendingTimerKind;

fn run(id: u64) -> RunId {
    RunId::new(id)
}

#[test]
fn identical_duplicate_replaces_existing_timer_with_new_deadline()
-> proptest::test_runner::TestCaseResult {
    let mut wheel = TimerWheel::new();
    let early = Instant::now() + Duration::from_millis(100);
    let later = Instant::now() + Duration::from_millis(500);

    proptest::prop_assert_eq!(wheel.insert(run(1), early, PendingTimerKind::Wait), Ok(()));
    proptest::prop_assert_eq!(wheel.insert(run(1), later, PendingTimerKind::Wait), Ok(()));

    proptest::prop_assert_eq!(wheel.len(), 1);
    let entry = wheel
        .get_entry(run(1))
        .ok_or_else(|| "entry should exist".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(entry.deadline, later);
    proptest::prop_assert_eq!(entry.kind, PendingTimerKind::Wait);
    Ok(())
}

#[test]
fn identical_duplicate_increments_generation() {
    let mut wheel = TimerWheel::new();
    let d1 = Instant::now();
    let d2 = d1 + Duration::from_millis(100);

    assert_eq!(wheel.insert(run(1), d1, PendingTimerKind::Wait), Ok(()));
    assert_eq!(wheel.get_entry(run(1)).map(|e| e.generation), Some(1));

    assert_eq!(wheel.insert(run(1), d2, PendingTimerKind::Wait), Ok(()));
    assert_eq!(wheel.get_entry(run(1)).map(|e| e.generation), Some(2));
}

#[test]
fn identical_duplicate_preserves_single_entry_with_latest_metadata()
-> proptest::test_runner::TestCaseResult {
    let mut wheel = TimerWheel::new();
    let d1 = Instant::now() + Duration::from_millis(200);
    let d2 = Instant::now() + Duration::from_millis(400);

    proptest::prop_assert_eq!(wheel.insert(run(1), d1, PendingTimerKind::Wait), Ok(()));
    proptest::prop_assert_eq!(wheel.insert(run(1), d2, PendingTimerKind::Ask), Ok(()));

    let entry = wheel
        .get_entry(run(1))
        .ok_or_else(|| "entry should exist".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(entry.kind, PendingTimerKind::Ask);
    proptest::prop_assert_eq!(entry.deadline, d2);
    proptest::prop_assert_eq!(entry.generation, 2);
    proptest::prop_assert_eq!(wheel.len(), 1);
    Ok(())
}

#[test]
fn new_run_creates_entry_without_affecting_existing_timers() {
    let mut wheel = TimerWheel::new();
    let now = Instant::now();

    assert_eq!(wheel.insert(run(1), now, PendingTimerKind::Wait), Ok(()));
    assert_eq!(wheel.len(), 1);

    assert_eq!(wheel.insert(run(2), now, PendingTimerKind::Ask), Ok(()));
    assert_eq!(wheel.len(), 2);

    assert_eq!(
        wheel.get_entry(run(1)).map(|e| e.kind),
        Some(PendingTimerKind::Wait)
    );
    assert_eq!(
        wheel.get_entry(run(2)).map(|e| e.kind),
        Some(PendingTimerKind::Ask)
    );
}

#[test]
fn new_run_entry_gets_generation_one() {
    let mut wheel = TimerWheel::new();
    assert_eq!(
        wheel.insert(run(10), Instant::now(), PendingTimerKind::Wait),
        Ok(())
    );
    assert_eq!(wheel.get_entry(run(10)).map(|e| e.generation), Some(1));
}

#[test]
fn same_run_different_kind_replaces_and_changes_kind() {
    let mut wheel = TimerWheel::new();
    let deadline = Instant::now();

    assert_eq!(
        wheel.insert(run(1), deadline, PendingTimerKind::Wait),
        Ok(())
    );
    assert_eq!(wheel.get_kind(run(1)), Some(PendingTimerKind::Wait));

    assert_eq!(
        wheel.insert(run(1), deadline, PendingTimerKind::Ask),
        Ok(())
    );
    assert_eq!(wheel.get_kind(run(1)), Some(PendingTimerKind::Ask));

    assert_eq!(wheel.len(), 1);
}

#[test]
fn same_run_different_deadline_replaces_while_preserving_count() {
    let mut wheel = TimerWheel::new();
    let d1 = Instant::now() + Duration::from_millis(100);
    let d2 = Instant::now() + Duration::from_millis(999);

    assert_eq!(wheel.insert(run(1), d1, PendingTimerKind::Wait), Ok(()));
    assert_eq!(wheel.get_entry(run(1)).map(|e| e.deadline), Some(d1));

    assert_eq!(wheel.insert(run(1), d2, PendingTimerKind::Wait), Ok(()));
    assert_eq!(wheel.get_entry(run(1)).map(|e| e.deadline), Some(d2));
    assert_eq!(wheel.len(), 1);
}

#[test]
fn cancel_then_reinsert_for_same_run_starts_fresh() {
    let mut wheel = TimerWheel::new();
    let deadline = Instant::now();

    assert_eq!(
        wheel.insert(run(1), deadline, PendingTimerKind::Wait),
        Ok(())
    );
    assert!(wheel.cancel(run(1)));

    assert_eq!(
        wheel.insert(run(1), deadline, PendingTimerKind::Ask),
        Ok(())
    );
    assert_eq!(wheel.get_entry(run(1)).map(|e| e.generation), Some(1));
    assert_eq!(wheel.len(), 1);
}
