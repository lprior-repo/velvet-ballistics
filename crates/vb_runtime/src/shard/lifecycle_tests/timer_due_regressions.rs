fn timer_due_regression_fixture(
    run: RunId,
) -> Result<
    (
        Shard,
        std::sync::Arc<crate::journal::VolatileRuntimeJournal>,
    ),
    proptest::test_runner::TestCaseError,
> {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    timer_due_regression_submit_wait(&mut shard, run)?;
    Ok((shard, journal))
}

fn timer_due_regression_submit_wait(
    shard: &mut Shard,
    run: RunId,
) -> proptest::test_runner::TestCaseResult {
    let workflow = wait_workflow().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("wait workflow fixture must compile")
    })?;
    shard
        .enqueue(ShardCommand::SubmitWithContracts {
            run,
            workflow,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0,
            )),
        })
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert!(shard.pending_timer_contains(run));
    Ok(())
}

fn timer_due_regression_set_deadline(
    shard: &mut Shard,
    run: RunId,
    deadline: std::time::Instant,
) -> Result<crate::shard::types::PendingTimer, proptest::test_runner::TestCaseError> {
    let mut timer = shard
        .pending_timer_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("owned timer must exist"))?;
    let original = timer;
    timer.deadline = deadline;
    let previous = shard
        .pending_timer_insert(run, timer)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(previous, Some(original));
    Ok(timer)
}

#[test]
fn timer_dst_checkout_refusal_precedes_wait_resolution() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(84_004);
    let other = RunId::new(84_005);
    let (mut shard, journal) = timer_due_regression_fixture(run)?;
    let timer = timer_due_regression_set_deadline(&mut shard, run, std::time::Instant::now())?;
    shard.max_active_runs = 1;
    shard.checked_out_run_insert(other)?;
    let before = shard.run_state_get(run).cloned();
    let events = journal.snapshot()?;
    let seq = shard.journal_seq_get(run);
    proptest::prop_assert_eq!(
        shard.handle_timer(run, timer.generation, timer.deadline, timer.kind),
        Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 1 })
    );
    proptest::prop_assert_eq!(journal.snapshot()?, events);
    proptest::prop_assert_eq!(shard.journal_seq_get(run), seq);
    proptest::prop_assert_eq!(shard.run_state_get(run), before.as_ref());
    proptest::prop_assert_eq!(shard.pending_timer_get(run), Some(timer));
    shard.checked_out_run_remove(other);
    shard.handle_timer(run, timer.generation, timer.deadline, timer.kind)?;
    proptest::prop_assert!(shard.terminal_runs_contains(run));
    proptest::prop_assert_eq!(count_events(&journal.snapshot()?, run, is_wait_resolved), 1);
    Ok(())
}

#[test]
fn owned_timer_fired_before_deadline_preserves_all_run_authority()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(84_001);
    let (mut shard, journal) = timer_due_regression_fixture(run)?;
    let deadline = std::time::Instant::now()
        .checked_add(std::time::Duration::from_secs(86_400))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("future Instant must be representable")
        })?;
    let timer = timer_due_regression_set_deadline(&mut shard, run, deadline)?;
    let before = shard
        .run_state_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run must exist"))?
        .clone();
    let sequence = shard.journal_seq_get(run);
    let events = journal
        .snapshot()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let completed = shard.counters().snapshot().runs_completed;
    proptest::prop_assert_eq!(
        before.frame.step_state(timer.step),
        Ok(vb_core::frame::StepState::Waiting)
    );
    let entry = shard
        .timer_entry(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("captured timer must exist"))?;
    shard
        .enqueue(ShardCommand::TimerFired {
            run: entry.run,
            generation: entry.generation,
            deadline: entry.deadline,
            kind: entry.kind,
        })
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidTimerFire));
    proptest::prop_assert_eq!(shard.run_state_get(run), Some(&before));
    proptest::prop_assert_eq!(shard.pending_timer_get(run), Some(timer));
    proptest::prop_assert_eq!(shard.journal_seq_get(run), sequence);
    proptest::prop_assert_eq!(
        journal
            .snapshot()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?,
        events
    );
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, completed);
    proptest::prop_assert!(!shard.terminal_runs_contains(run));
    Ok(())
}

#[test]
fn idle_tick_resolves_only_due_owned_timer_once() -> proptest::test_runner::TestCaseResult {
    let future_run = RunId::new(84_002);
    let due_run = RunId::new(84_003);
    let (mut shard, journal) = timer_due_regression_fixture(future_run)?;
    let future_deadline = std::time::Instant::now()
        .checked_add(std::time::Duration::from_secs(86_400))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("future Instant must be representable")
        })?;
    let future_timer = timer_due_regression_set_deadline(&mut shard, future_run, future_deadline)?;
    timer_due_regression_submit_wait(&mut shard, due_run)?;
    let due_timer =
        timer_due_regression_set_deadline(&mut shard, due_run, std::time::Instant::now())?;
    let future_before = shard
        .run_state_get(future_run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("future run must exist"))?
        .clone();
    let future_sequence = shard.journal_seq_get(future_run);
    let unowned = shard.pending_timer_insert(RunId::new(84_004), due_timer);
    proptest::prop_assert_eq!(unowned, Err(RuntimeError::RunNotFound));
    proptest::prop_assert_eq!(shard.command_queue_len(), 0);
    proptest::prop_assert_eq!(shard.pending_timer_count(), 2);
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert!(shard.terminal_runs_contains(due_run));
    proptest::prop_assert!(!shard.run_state_contains(due_run));
    proptest::prop_assert_eq!(shard.pending_timer_get(due_run), None);
    proptest::prop_assert_eq!(shard.run_state_get(future_run), Some(&future_before));
    proptest::prop_assert_eq!(shard.pending_timer_get(future_run), Some(future_timer));
    proptest::prop_assert_eq!(shard.journal_seq_get(future_run), future_sequence);
    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    let after = journal
        .snapshot()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(
        after
            .iter()
            .filter(|event| matches!(
                event,
                RuntimeJournalEvent::WaitResolved { run, .. } if *run == due_run
            ))
            .count(),
        1
    );
    proptest::prop_assert!(
        !after.iter().any(|event| matches!(
            event,
            RuntimeJournalEvent::WaitResolved { run, .. } if *run == future_run
        )),
        "assertion failed: {}",
        stringify!(!after.iter().any(|event| matches!(
            event,
            RuntimeJournalEvent::WaitResolved { run, .. } if *run == future_run
        )))
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        journal
            .snapshot()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?,
        after
    );
    proptest::prop_assert_eq!(shard.pending_timer_get(future_run), Some(future_timer));
    proptest::prop_assert_eq!(shard.run_state_get(future_run), Some(&future_before));
    Ok(())
}
