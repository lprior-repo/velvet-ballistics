use std::time::Duration;

fn collect_wait_resolved_runs(
    journal: &std::sync::Arc<crate::journal::VolatileRuntimeJournal>,
) -> Result<Vec<RunId>, String> {
    let events = journal.snapshot().map_err(|error| format!("{error:?}"))?;
    Ok(events
        .iter()
        .filter_map(|event| match event {
            RuntimeJournalEvent::WaitResolved { run, .. } => Some(*run),
            _ => None,
        })
        .collect())
}

fn assert_idle_tick_keeps_journal(
    shard: &mut Shard,
    journal: &std::sync::Arc<crate::journal::VolatileRuntimeJournal>,
    before: &Vec<crate::journal::RuntimeJournalEvent>,
) -> proptest::test_runner::TestCaseResult {
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        &journal
            .snapshot()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?,
        &*before
    );
    Ok(())
}

fn assert_timer_unchanged(
    shard: &Shard,
    run: RunId,
    expected: &crate::shard::types::PendingTimer,
) -> proptest::test_runner::TestCaseResult {
    let actual = shard
        .pending_timer_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("timer must remain owned"))?;
    proptest::prop_assert_eq!(&actual, expected);
    Ok(())
}

fn setup_due_high_low(
    high_run: RunId,
    low_run: RunId,
) -> Result<
    (
        Shard,
        std::sync::Arc<crate::journal::VolatileRuntimeJournal>,
        crate::shard::types::PendingTimer,
    ),
    proptest::test_runner::TestCaseError,
> {
    let (mut shard, journal) = timer_due_regression_fixture(high_run)?;
    timer_due_regression_submit_wait(&mut shard, low_run)?;
    let due = std::time::Instant::now();
    let high_timer = timer_due_regression_set_deadline(&mut shard, high_run, due)?;
    timer_due_regression_set_deadline(&mut shard, low_run, due)?;
    proptest::prop_assert_eq!(shard.command_queue_len(), 0);
    proptest::prop_assert_eq!(shard.pending_timer_count(), 2);
    Ok((shard, journal, high_timer))
}

fn future_timer_replacement(
    old: crate::shard::types::PendingTimer,
) -> Result<crate::shard::types::PendingTimer, String> {
    let deadline = old
        .deadline
        .checked_add(Duration::from_secs(86_400))
        .ok_or("deadline must be representable")?;
    let generation = old
        .generation
        .checked_add(1)
        .ok_or("generation must increment")?;
    let mut replacement = old.clone();
    replacement.deadline = deadline;
    replacement.generation = generation;
    Ok(replacement)
}

fn insert_replacement(
    shard: &mut Shard,
    run: RunId,
    old: crate::shard::types::PendingTimer,
    replacement: crate::shard::types::PendingTimer,
) -> Result<crate::shard::timer_wheel::TimerEntry, proptest::test_runner::TestCaseError> {
    let previous = shard
        .pending_timer_insert(run, replacement.clone())
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(previous, Some(old));
    let expected = crate::shard::timer_wheel::TimerEntry {
        run,
        generation: replacement.generation,
        deadline: replacement.deadline,
        kind: replacement.kind,
    };
    proptest::prop_assert_eq!(shard.timer_entry(run), Some(expected));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    Ok(expected)
}

fn assert_replacement_unchanged(
    shard: &Shard,
    run: RunId,
    timer: &crate::shard::types::PendingTimer,
    entry: crate::shard::timer_wheel::TimerEntry,
) -> proptest::test_runner::TestCaseResult {
    assert_timer_unchanged(shard, run, timer)?;
    proptest::prop_assert_eq!(shard.timer_entry(run), Some(entry));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    Ok(())
}

fn cancel_and_check_survivor(
    shard: &mut Shard,
    journal: &std::sync::Arc<crate::journal::VolatileRuntimeJournal>,
    survivor: RunId,
    cancelled: RunId,
    timer: &crate::shard::types::PendingTimer,
) -> proptest::test_runner::TestCaseResult {
    let state = shard
        .run_state_get(survivor)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("survivor must exist"))?
        .clone();
    shard
        .enqueue(ShardCommand::Cancel {
            run: cancelled,
            reason: None,
        })
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.run_state_get(survivor), Some(&state));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    proptest::prop_assert_eq!(shard.pending_timer_get(cancelled), None);
    assert_timer_unchanged(shard, survivor, timer)?;
    proptest::prop_assert_eq!(
        collect_wait_resolved_runs(journal).map_err(proptest::test_runner::TestCaseError::fail)?,
        Vec::<RunId>::new()
    );
    Ok(())
}

#[test]
fn timer_wheel_shard_same_deadline_fires_lower_run_first() -> proptest::test_runner::TestCaseResult
{
    let high = RunId::new(90_002);
    let low = RunId::new(90_001);
    let (mut shard, journal, high_timer) = setup_due_high_low(high, low)?;
    proptest::prop_assert_eq!(
        collect_wait_resolved_runs(&journal).map_err(proptest::test_runner::TestCaseError::fail)?,
        Vec::<RunId>::new()
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert!(shard.terminal_runs_contains(low));
    proptest::prop_assert!(shard.run_state_contains(high));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    assert_timer_unchanged(&shard, high, &high_timer)?;
    proptest::prop_assert_eq!(
        collect_wait_resolved_runs(&journal).map_err(proptest::test_runner::TestCaseError::fail)?,
        vec![low]
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert!(shard.terminal_runs_contains(high));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    let resolved =
        collect_wait_resolved_runs(&journal).map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(&resolved, &vec![low, high]);
    let after = journal
        .snapshot()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    assert_idle_tick_keeps_journal(&mut shard, &journal, &after)?;
    proptest::prop_assert_eq!(
        collect_wait_resolved_runs(&journal).map_err(proptest::test_runner::TestCaseError::fail)?,
        resolved
    );
    Ok(())
}

#[test]
fn timer_wheel_shard_same_run_replacement_uses_new_deadline_and_generation()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(90_010);
    let (mut shard, journal) = timer_due_regression_fixture(run)?;
    let old_deadline = std::time::Instant::now();
    let old = timer_due_regression_set_deadline(&mut shard, run, old_deadline)?;
    let replacement = future_timer_replacement(old.clone())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let entry = insert_replacement(&mut shard, run, old, replacement.clone())?;
    let journal_before = journal
        .snapshot()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let state_before = shard
        .run_state_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run must remain live"))?
        .clone();
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert!(!shard.terminal_runs_contains(run));
    proptest::prop_assert_eq!(shard.run_state_get(run), Some(&state_before));
    assert_replacement_unchanged(&shard, run, &replacement, entry)?;
    proptest::prop_assert_eq!(
        collect_wait_resolved_runs(&journal).map_err(proptest::test_runner::TestCaseError::fail)?,
        Vec::<RunId>::new()
    );
    proptest::prop_assert_eq!(
        journal
            .snapshot()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?,
        journal_before
    );
    Ok(())
}

#[test]
fn timer_wheel_shard_cancel_removes_one_same_time_entry_and_prevents_resolution()
-> proptest::test_runner::TestCaseResult {
    let survivor = RunId::new(90_020);
    let cancelled = RunId::new(90_021);
    let (mut shard, journal) = timer_due_regression_fixture(survivor)?;
    timer_due_regression_submit_wait(&mut shard, cancelled)?;
    let due = std::time::Instant::now();
    let survivor_timer = timer_due_regression_set_deadline(&mut shard, survivor, due)?;
    timer_due_regression_set_deadline(&mut shard, cancelled, due)?;
    proptest::prop_assert_eq!(shard.pending_timer_count(), 2);
    cancel_and_check_survivor(&mut shard, &journal, survivor, cancelled, &survivor_timer)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert!(shard.terminal_runs_contains(survivor));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.pending_timer_get(survivor), None);
    let resolved =
        collect_wait_resolved_runs(&journal).map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(&resolved, &vec![survivor]);
    let after = journal
        .snapshot()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    assert_idle_tick_keeps_journal(&mut shard, &journal, &after)?;
    proptest::prop_assert_eq!(
        collect_wait_resolved_runs(&journal).map_err(proptest::test_runner::TestCaseError::fail)?,
        resolved
    );
    Ok(())
}

#[test]
fn timer_wheel_shard_insert_non_live_run_fails_without_mutation()
-> proptest::test_runner::TestCaseResult {
    let live = RunId::new(90_030);
    let (mut shard, journal) = timer_due_regression_fixture(live)?;
    let captured = shard
        .pending_timer_get(live)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("fixture timer must exist"))?;
    let entry_before = shard
        .timer_entry(live)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("timer entry must exist"))?;
    let pending_before = shard.pending_timer_clone();
    let count_before = shard.pending_timer_count();
    let counters_before = shard.counters().snapshot();
    let journal_before = journal
        .snapshot()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let result = shard.pending_timer_insert(RunId::new(90_099), captured.clone());
    proptest::prop_assert_eq!(result, Err(RuntimeError::RunNotFound));
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters_before);
    proptest::prop_assert_eq!(shard.pending_timer_clone(), pending_before);
    proptest::prop_assert_eq!(shard.pending_timer_count(), count_before);
    assert_timer_unchanged(&shard, live, &captured)?;
    proptest::prop_assert_eq!(shard.timer_entry(live), Some(entry_before));
    proptest::prop_assert_eq!(
        journal
            .snapshot()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?,
        journal_before
    );
    Ok(())
}

#[test]
fn timer_wheel_shard_later_replacement_empty_tick_resolves_once()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(90_040);
    let (mut shard, journal) = timer_due_regression_fixture(run)?;
    let now = std::time::Instant::now();
    let old_deadline = now
        .checked_sub(Duration::from_secs(30))
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("old deadline"))?;
    let old = timer_due_regression_set_deadline(&mut shard, run, old_deadline)?;
    let replacement = crate::shard::PendingTimer {
        deadline: now
            .checked_add(Duration::from_millis(10))
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("later deadline"))?,
        generation: old
            .generation
            .checked_add(1)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("next generation"))?,
        ..old
    };
    insert_replacement(&mut shard, run, old, replacement)?;
    let before = journal.snapshot()?;
    proptest::prop_assert_eq!(shard.run_aggregate.pending_timer_due_peek(now), None);
    proptest::prop_assert_eq!(shard.command_queue_len(), 0);
    std::thread::sleep(
        replacement
            .deadline
            .saturating_duration_since(std::time::Instant::now()),
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.pending_timer_get(run), None);
    proptest::prop_assert_eq!(shard.timer_entry(run), None);
    proptest::prop_assert_eq!(shard.run_state_get(run), None);
    proptest::prop_assert!(shard.terminal_runs_contains(run));
    let after = journal.snapshot()?;
    proptest::prop_assert_eq!(after.get(..before.len()), Some(before.as_slice()));
    proptest::prop_assert_eq!(wait_resolution_count(&after, run), 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    let counters = shard.counters().snapshot();
    assert_idle_tick_preserves_wait_journal(&mut shard, &journal, run, &after)?;
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters);
    Ok(())
}
