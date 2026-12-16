fn repeated_timed_ask_workflow() -> Result<CompiledWorkflow, proptest::test_runner::TestCaseError> {
    use vb_core::workflow::node;

    let mut parts = ask_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("ask workflow"))?
        .to_parts();
    let mut nodes = parts.nodes.into_vec();
    nodes.truncate(2);
    let body = StepIdx::new(3);
    let resume = StepIdx::new(4);
    let check = StepIdx::new(5);
    let done = StepIdx::new(6);
    let answer = SlotIdx::new(2);
    let attempt_slot = SlotIdx::new(3);
    nodes.extend([
        node(
            StepIdx::new(2),
            CompiledNodeKind::RepeatStart {
                max_attempts: 2.into(),
                body,
                done,
            },
            Some(attempt_slot),
            None,
        ),
        node(
            body,
            CompiledNodeKind::Ask {
                prompt: SlotIdx::ZERO,
                timeout_slot: Some(SlotIdx::new(1)).into(),
            },
            Some(answer),
            Some(resume),
        ),
        node(
            resume,
            CompiledNodeKind::AskResume { answer },
            None,
            Some(check),
        ),
        node(
            check,
            CompiledNodeKind::RepeatCheck { attempt_slot, done },
            Some(attempt_slot),
            Some(body),
        ),
        node(
            done,
            CompiledNodeKind::Finish { result: answer },
            None,
            None,
        ),
    ]);
    parts.nodes = nodes.into_boxed_slice();
    parts.slot_count = 4;
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

fn submit_timed_ask_fixture(
    shard: &mut Shard,
    run: RunId,
    workflow: CompiledWorkflow,
) -> proptest::test_runner::TestCaseResult {
    shard.enqueue(ShardCommand::SubmitWithContracts {
        run,
        workflow,
        caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
        action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(0)),
    })?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    Ok(())
}

#[test]
fn second_visit_ask_expiry_does_not_reuse_first_answer() -> proptest::test_runner::TestCaseResult {
    use crate::shard::helpers::timer::with_test_time;

    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(
        ShardConfig {
            step_budget_per_tick: 16,
            ..small_config()
        },
        journal.clone(),
    )?;
    let run = RunId::new(84_032);
    let step = StepIdx::new(3);
    let answer_slot = SlotIdx::new(2);
    let origin = std::time::Instant::now();
    with_test_time(
        origin,
        Some(1_000),
        || -> proptest::test_runner::TestCaseResult {
            submit_timed_ask_fixture(&mut shard, run, repeated_timed_ask_workflow()?)?;
            let ticket = shard
                .lookup_pending_ask_ticket(run, step)
                .ok_or_else(|| proptest::test_runner::TestCaseError::fail("first Ask ticket"))?;
            shard.enqueue(ShardCommand::AskAnswered {
                answer: AskAnswer {
                    ticket,
                    answer_slot,
                    value: SlotValue::I64(73),
                    taint: Taint::Clean,
                    encoded_len: 0,
                },
            })?;
            proptest::prop_assert_eq!(shard.tick(), Ok(true));
            let second = shard
                .lookup_pending_ask_ticket(run, step)
                .ok_or_else(|| proptest::test_runner::TestCaseError::fail("second Ask ticket"))?;
            proptest::prop_assert_ne!(second, ticket);
            Ok(())
        },
    )?;
    let state = shard
        .run_state_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("second Ask suspended run"))?;
    proptest::prop_assert_eq!(state.frame.read_slot(answer_slot), Ok(&SlotValue::I64(73)));
    let timer = shard
        .timer_entry(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("second Ask timer"))?;
    let prefix = journal.snapshot()?;
    with_test_time(timer.deadline, Some(1_010), || {
        proptest::prop_assert_eq!(shard.tick(), Ok(true));
        shard.enqueue(ShardCommand::TimerFired {
            run,
            generation: timer.generation,
            deadline: timer.deadline,
            kind: timer.kind,
        })?;
        proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidTimerFire));
        Ok::<_, proptest::test_runner::TestCaseError>(())
    })?;
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 0);
    proptest::prop_assert_eq!(shard.lookup_pending_ask_ticket(run, step), None);
    proptest::prop_assert_eq!(shard.timer_entry(run), None);
    let events = journal.snapshot()?;
    proptest::prop_assert_eq!(events.get(..prefix.len()), Some(prefix.as_slice()));
    let terminal = [
        RuntimeJournalEvent::AskTimedOut { run, step },
        RuntimeJournalEvent::RunFailed { run, attempt: 1 },
    ];
    proptest::prop_assert_eq!(events.get(prefix.len()..), Some(terminal.as_slice()));
    Ok(())
}

#[test]
fn answered_ask_cancels_only_own_timer_and_stale_fire_preserves_authority()
-> proptest::test_runner::TestCaseResult {
    let ask = RunId::new(84_030);
    let wait = RunId::new(84_031);
    let (mut shard, journal) = timer_due_regression_fixture(wait)?;
    let future = std::time::Instant::now()
        .checked_add(std::time::Duration::from_secs(86_400))
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("future deadline"))?;
    let wait_timer = timer_due_regression_set_deadline(&mut shard, wait, future)?;
    shard.enqueue(ShardCommand::SubmitWithContracts {
        run: ask,
        workflow: ask_workflow()
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("ask workflow"))?,
        caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
        action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(0)),
    })?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    timer_due_regression_set_deadline(&mut shard, ask, future)?;
    let stale = shard
        .timer_entry(ask)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("ask timer"))?;
    let ticket = shard
        .lookup_pending_ask_ticket(ask, StepIdx::new(2))
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("ask ticket"))?;
    let wait_state = shard
        .run_state_get(wait)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("wait state"))?
        .clone();
    let wait_seq = shard.journal_seq_get(wait);
    let wait_status = shard.runtime_state_get(wait);
    proptest::prop_assert_eq!(shard.pending_timer_count(), 2);
    shard.enqueue(ShardCommand::AskAnswered {
        answer: AskAnswer {
            ticket,
            answer_slot: SlotIdx::new(2),
            value: SlotValue::I64(42),
            taint: Taint::Clean,
            encoded_len: 0,
        },
    })?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    proptest::prop_assert_eq!(shard.pending_timer_get(ask), None);
    proptest::prop_assert_eq!(shard.timer_entry(ask), None);
    proptest::prop_assert_eq!(shard.lookup_pending_ask_ticket(ask, StepIdx::new(2)), None);
    proptest::prop_assert!(shard.terminal_runs_contains(ask));
    proptest::prop_assert_eq!(shard.run_state_get(ask), None);
    proptest::prop_assert_eq!(shard.pending_timer_get(wait), Some(wait_timer));
    proptest::prop_assert_eq!(shard.run_state_get(wait), Some(&wait_state));
    proptest::prop_assert_eq!(shard.journal_seq_get(wait), wait_seq);
    proptest::prop_assert_eq!(shard.runtime_state_get(wait), wait_status);
    let events = journal.snapshot()?;
    proptest::prop_assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event,
        RuntimeJournalEvent::AskAnswered { run, .. } if *run == ask))
            .count(),
        1
    );
    proptest::prop_assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event,
        RuntimeJournalEvent::AskTimedOut { run, .. } if *run == ask))
            .count(),
        0
    );
    let counters = shard.counters().snapshot();
    let ask_seq = shard.journal_seq_get(ask);
    let ask_status = shard.runtime_state_get(ask);
    shard.enqueue(ShardCommand::TimerFired {
        run: stale.run,
        generation: stale.generation,
        deadline: stale.deadline,
        kind: stale.kind,
    })?;
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidTimerFire));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    proptest::prop_assert_eq!(shard.pending_timer_get(wait), Some(wait_timer));
    proptest::prop_assert_eq!(shard.run_state_get(wait), Some(&wait_state));
    proptest::prop_assert_eq!(shard.journal_seq_get(wait), wait_seq);
    proptest::prop_assert_eq!(shard.runtime_state_get(wait), wait_status);
    proptest::prop_assert_eq!(shard.journal_seq_get(ask), ask_seq);
    proptest::prop_assert_eq!(shard.runtime_state_get(ask), ask_status);
    proptest::prop_assert_eq!(shard.run_state_get(ask), None);
    proptest::prop_assert!(shard.terminal_runs_contains(ask));
    proptest::prop_assert_eq!(shard.pending_timer_get(ask), None);
    proptest::prop_assert_eq!(shard.lookup_pending_ask_ticket(ask, StepIdx::new(2)), None);
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters);
    proptest::prop_assert_eq!(journal.snapshot()?, events);
    Ok(())
}
