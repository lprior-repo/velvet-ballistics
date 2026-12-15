#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_core::ids::RunId;
use vb_runtime::shard::timer_wheel::TimerWheel;
use vb_runtime::shard::types::PendingTimerKind;

#[test]
fn timer_wheel_insert_and_cancel_round_trip() -> Result<(), Box<dyn std::error::Error>> {
    let mut wheel = TimerWheel::new();
    let now = std::time::Instant::now();

    ensure!(wheel.is_empty(), "new timer wheel must be empty")?;

    wheel
        .insert(RunId::new(1), now, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;
    ensure!(!wheel.is_empty(), "wheel must not be empty after insert")?;
    try_assert_eq!(wheel.len(), 1, "wheel must have 1 timer after insert")?;

    let cancelled = wheel.cancel(RunId::new(1));
    ensure!(cancelled, "cancel must return true for existing timer")?;
    ensure!(wheel.is_empty(), "wheel must be empty after cancel")?;
    Ok(())
}

#[test]
fn timer_wheel_cancel_nonexistent_returns_false() {
    let mut wheel = TimerWheel::new();
    let result = wheel.cancel(RunId::new(99));
    assert!(!result, "cancel must return false for nonexistent timer");
}

#[test]
fn timer_wheel_replace_updates_deadline_and_kind() -> Result<(), Box<dyn std::error::Error>> {
    let mut wheel = TimerWheel::new();
    let now = std::time::Instant::now();
    let d1 = now
        .checked_add(std::time::Duration::from_millis(10))
        .ok_or("instant add overflow")?;
    let d2 = now
        .checked_add(std::time::Duration::from_millis(20))
        .ok_or("instant add overflow")?;

    wheel
        .insert(RunId::new(1), d1, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;
    try_assert_eq!(wheel.get_kind(RunId::new(1)), Some(PendingTimerKind::Wait))?;
    try_assert_eq!(wheel.next_deadline(), Some(d1))?;

    wheel
        .insert(RunId::new(1), d2, PendingTimerKind::Ask)
        .map_err(|e| format!("{e:?}"))?;
    try_assert_eq!(
        wheel.len(),
        1,
        "wheel must still have only 1 timer after replace"
    )?;
    try_assert_eq!(wheel.get_kind(RunId::new(1)), Some(PendingTimerKind::Ask))?;
    try_assert_eq!(
        wheel.next_deadline(),
        Some(d2),
        "next deadline must be the new deadline"
    )?;
    Ok(())
}

#[test]
fn timer_wheel_fire_expired_returns_only_past_deadlines() -> Result<(), Box<dyn std::error::Error>>
{
    let mut wheel = TimerWheel::new();
    let now = std::time::Instant::now();
    let past = now
        .checked_sub(std::time::Duration::from_millis(100))
        .ok_or("instant sub underflow")?;
    let future = now
        .checked_add(std::time::Duration::from_secs(60))
        .ok_or("instant add overflow")?;

    wheel
        .insert(RunId::new(1), past, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;
    wheel
        .insert(RunId::new(2), future, PendingTimerKind::Ask)
        .map_err(|e| format!("{e:?}"))?;

    let fired = wheel.fire_expired(now);

    try_assert_eq!(fired.len(), 1, "only 1 timer must fire (the past one)")?;
    try_assert_eq!(
        fired.first().map(|e| e.run),
        Some(RunId::new(1)),
        "fired timer must be run 1 (the past deadline)"
    )?;
    try_assert_eq!(wheel.len(), 1, "wheel must still contain the future timer")?;
    Ok(())
}

#[test]
fn timer_wheel_fire_expired_at_exact_deadline_fires() -> Result<(), Box<dyn std::error::Error>> {
    let mut wheel = TimerWheel::new();
    let deadline = std::time::Instant::now();

    wheel
        .insert(RunId::new(1), deadline, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;
    let fired = wheel.fire_expired(deadline);

    try_assert_eq!(fired.len(), 1, "timer must fire at exact deadline")?;
    try_assert_eq!(fired.first().map(|e| e.run), Some(RunId::new(1)))?;
    Ok(())
}

#[test]
fn timer_wheel_fire_expired_returns_deadline_order() -> Result<(), Box<dyn std::error::Error>> {
    let mut wheel = TimerWheel::new();
    let now = std::time::Instant::now();
    let d1 = now
        .checked_sub(std::time::Duration::from_millis(200))
        .ok_or("instant sub underflow")?;
    let d2 = now
        .checked_sub(std::time::Duration::from_millis(100))
        .ok_or("instant sub underflow")?;

    wheel
        .insert(RunId::new(1), d1, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;
    wheel
        .insert(RunId::new(2), d2, PendingTimerKind::Ask)
        .map_err(|e| format!("{e:?}"))?;

    let fired = wheel.fire_expired(now);

    try_assert_eq!(fired.len(), 2, "both expired timers must fire")?;
    try_assert_eq!(
        fired.first().map(|e| e.run),
        Some(RunId::new(1)),
        "earlier deadline must fire first"
    )?;
    try_assert_eq!(
        fired.get(1).map(|e| e.run),
        Some(RunId::new(2)),
        "later deadline must fire second"
    )?;
    ensure!(
        wheel.is_empty(),
        "wheel must be empty after draining all expired"
    )?;
    Ok(())
}

#[test]
fn timer_wheel_multiple_runs_at_same_deadline() -> Result<(), Box<dyn std::error::Error>> {
    let mut wheel = TimerWheel::new();
    let now = std::time::Instant::now();
    let deadline = now
        .checked_add(std::time::Duration::from_millis(50))
        .ok_or("instant add overflow")?;

    wheel
        .insert(RunId::new(1), deadline, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;
    wheel
        .insert(RunId::new(2), deadline, PendingTimerKind::Ask)
        .map_err(|e| format!("{e:?}"))?;
    wheel
        .insert(RunId::new(3), deadline, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;

    try_assert_eq!(wheel.len(), 3, "wheel must have 3 timers")?;
    let fired = wheel.fire_expired(deadline);

    try_assert_eq!(fired.len(), 3, "all 3 timers must fire at deadline")?;
    ensure!(wheel.is_empty(), "wheel must be empty after firing")?;
    Ok(())
}

#[test]
fn timer_wheel_generation_increments_on_replace() -> Result<(), Box<dyn std::error::Error>> {
    let mut wheel = TimerWheel::new();
    let now = std::time::Instant::now();

    wheel
        .insert(RunId::new(1), now, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;
    let entry1 = wheel.get_entry(RunId::new(1)).ok_or("expected entry1")?;
    try_assert_eq!(entry1.generation, 1, "first insert must have generation=1")?;

    let later = now
        .checked_add(std::time::Duration::from_secs(1))
        .ok_or("instant add overflow")?;
    wheel
        .insert(RunId::new(1), later, PendingTimerKind::Ask)
        .map_err(|e| format!("{e:?}"))?;
    let entry2 = wheel.get_entry(RunId::new(1)).ok_or("expected entry2")?;
    try_assert_eq!(
        entry2.generation,
        2,
        "replacement must increment generation"
    )?;
    try_assert_eq!(entry2.kind, PendingTimerKind::Ask, "kind must be updated")?;
    Ok(())
}

#[test]
fn timer_wheel_next_deadline_returns_earliest() -> Result<(), Box<dyn std::error::Error>> {
    let mut wheel = TimerWheel::new();
    let now = std::time::Instant::now();
    let early = now
        .checked_add(std::time::Duration::from_millis(10))
        .ok_or("instant add overflow")?;
    let late = now
        .checked_add(std::time::Duration::from_millis(100))
        .ok_or("instant add overflow")?;

    wheel
        .insert(RunId::new(1), late, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;
    wheel
        .insert(RunId::new(2), early, PendingTimerKind::Ask)
        .map_err(|e| format!("{e:?}"))?;

    try_assert_eq!(
        wheel.next_deadline(),
        Some(early),
        "next_deadline must return earliest"
    )?;
    Ok(())
}

#[test]
fn timer_wheel_next_deadline_none_when_empty() {
    let wheel = TimerWheel::new();
    assert!(
        wheel.next_deadline().is_none(),
        "empty wheel must have no next_deadline"
    );
}

#[test]
fn timer_wheel_next_deadline_updates_after_fire() -> Result<(), Box<dyn std::error::Error>> {
    let mut wheel = TimerWheel::new();
    let now = std::time::Instant::now();
    let d1 = now
        .checked_sub(std::time::Duration::from_millis(50))
        .ok_or("instant sub underflow")?;
    let d2 = now
        .checked_add(std::time::Duration::from_millis(100))
        .ok_or("instant add overflow")?;

    wheel
        .insert(RunId::new(1), d1, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;
    wheel
        .insert(RunId::new(2), d2, PendingTimerKind::Ask)
        .map_err(|e| format!("{e:?}"))?;

    try_assert_eq!(
        wheel.next_deadline(),
        Some(d1),
        "initial next_deadline is the past deadline"
    )?;

    wheel.fire_expired(now);

    try_assert_eq!(
        wheel.next_deadline(),
        Some(d2),
        "next_deadline must be d2 after firing d1"
    )?;
    Ok(())
}

#[test]
fn timer_wheel_len_tracks_active_timers() -> Result<(), Box<dyn std::error::Error>> {
    let mut wheel = TimerWheel::new();
    let now = std::time::Instant::now();

    try_assert_eq!(wheel.len(), 0, "new wheel must have len=0")?;

    wheel
        .insert(RunId::new(1), now, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;
    try_assert_eq!(wheel.len(), 1)?;

    wheel
        .insert(RunId::new(2), now, PendingTimerKind::Ask)
        .map_err(|e| format!("{e:?}"))?;
    try_assert_eq!(wheel.len(), 2)?;

    wheel.cancel(RunId::new(1));
    try_assert_eq!(wheel.len(), 1)?;

    wheel.cancel(RunId::new(2));
    try_assert_eq!(wheel.len(), 0)?;
    Ok(())
}

#[test]
fn timer_wheel_get_entry_returns_correct_entry() -> Result<(), Box<dyn std::error::Error>> {
    let mut wheel = TimerWheel::new();
    let now = std::time::Instant::now();

    wheel
        .insert(RunId::new(1), now, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;
    let e = wheel
        .get_entry(RunId::new(1))
        .ok_or("get_entry must return Some for existing run")?;
    try_assert_eq!(e.run, RunId::new(1))?;
    try_assert_eq!(e.generation, 1)?;
    try_assert_eq!(e.kind, PendingTimerKind::Wait)?;
    Ok(())
}

#[test]
fn timer_wheel_get_kind_returns_correct_kind() -> Result<(), Box<dyn std::error::Error>> {
    let mut wheel = TimerWheel::new();
    let now = std::time::Instant::now();

    try_assert_eq!(
        wheel.get_kind(RunId::new(1)),
        None,
        "get_kind must return None for unknown run"
    )?;

    wheel
        .insert(RunId::new(1), now, PendingTimerKind::Ask)
        .map_err(|e| format!("{e:?}"))?;
    try_assert_eq!(wheel.get_kind(RunId::new(1)), Some(PendingTimerKind::Ask))?;
    Ok(())
}

#[test]
fn timer_wheel_default_is_empty() {
    let wheel = TimerWheel::default();
    assert!(wheel.is_empty());
    assert_eq!(wheel.len(), 0);
}

#[test]
fn timer_wheel_run_lookup_after_insert() -> Result<(), Box<dyn std::error::Error>> {
    let mut wheel = TimerWheel::new();
    let now = std::time::Instant::now();

    wheel
        .insert(RunId::new(42), now, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;

    let entry = wheel
        .get_entry(RunId::new(42))
        .ok_or("must find timer by run id")?;
    try_assert_eq!(entry.run, RunId::new(42))?;
    Ok(())
}

#[test]
fn timer_wheel_cancel_removes_from_both_indexes() -> Result<(), Box<dyn std::error::Error>> {
    let mut wheel = TimerWheel::new();
    let now = std::time::Instant::now();

    wheel
        .insert(RunId::new(1), now, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;
    ensure!(wheel.get_entry(RunId::new(1)).is_some())?;

    wheel.cancel(RunId::new(1));

    ensure!(
        wheel.get_entry(RunId::new(1)).is_none(),
        "run lookup must be None after cancel"
    )?;
    ensure!(wheel.is_empty(), "wheel must be empty after cancel")?;
    Ok(())
}

#[test]
fn timer_wheel_is_empty_reflects_actual_state() -> Result<(), Box<dyn std::error::Error>> {
    let mut wheel = TimerWheel::new();
    let now = std::time::Instant::now();

    ensure!(wheel.is_empty(), "new wheel must be empty")?;

    wheel
        .insert(RunId::new(1), now, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;
    ensure!(!wheel.is_empty(), "wheel with 1 timer must not be empty")?;

    wheel.cancel(RunId::new(1));
    ensure!(wheel.is_empty(), "wheel after cancel must be empty")?;
    Ok(())
}

#[test]
fn timer_wheel_fire_expired_ignores_future_timers() -> Result<(), Box<dyn std::error::Error>> {
    let mut wheel = TimerWheel::new();
    let now = std::time::Instant::now();
    let future1 = now
        .checked_add(std::time::Duration::from_secs(5))
        .ok_or("instant add overflow")?;
    let future2 = now
        .checked_add(std::time::Duration::from_secs(10))
        .ok_or("instant add overflow")?;

    wheel
        .insert(RunId::new(1), future1, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;
    wheel
        .insert(RunId::new(2), future2, PendingTimerKind::Ask)
        .map_err(|e| format!("{e:?}"))?;

    let fired = wheel.fire_expired(now);

    ensure!(
        fired.is_empty(),
        "no timers must fire when none are expired"
    )?;
    try_assert_eq!(wheel.len(), 2, "both timers must still be in wheel")?;
    Ok(())
}

#[test]
fn timer_wheel_cancel_one_does_not_affect_others() -> Result<(), Box<dyn std::error::Error>> {
    let mut wheel = TimerWheel::new();
    let now = std::time::Instant::now();

    wheel
        .insert(RunId::new(1), now, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;
    wheel
        .insert(RunId::new(2), now, PendingTimerKind::Ask)
        .map_err(|e| format!("{e:?}"))?;
    wheel
        .insert(RunId::new(3), now, PendingTimerKind::Wait)
        .map_err(|e| format!("{e:?}"))?;

    wheel.cancel(RunId::new(2));

    try_assert_eq!(wheel.len(), 2, "wheel must have 2 timers after cancel")?;
    ensure!(
        wheel.get_entry(RunId::new(1)).is_some(),
        "run 1 still present"
    )?;
    ensure!(wheel.get_entry(RunId::new(2)).is_none(), "run 2 removed")?;
    ensure!(
        wheel.get_entry(RunId::new(3)).is_some(),
        "run 3 still present"
    )?;
    Ok(())
}
