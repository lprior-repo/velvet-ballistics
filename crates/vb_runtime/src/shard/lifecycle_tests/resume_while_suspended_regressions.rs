fn resume_suspended_wait_no_successor_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_deadline = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let wait = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::WaitUntil {
            deadline_slot: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("wait_without_successor"),
        digest: WorkflowDigest::from_bytes([6; 32]),
        nodes: Box::from([set_deadline, wait]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(10)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn resume_suspended_count_run_events(
    events: &[RuntimeJournalEvent],
    run: RunId,
    matches: fn(&RuntimeJournalEvent, RunId) -> bool,
) -> usize {
    events.iter().filter(|event| matches(event, run)).count()
}

fn resume_suspended_is_run_failed(event: &RuntimeJournalEvent, run: RunId) -> bool {
    matches!(event, RuntimeJournalEvent::RunFailed { run: r, .. } if *r == run)
}

fn resume_suspended_is_ask_answered(event: &RuntimeJournalEvent, run: RunId) -> bool {
    matches!(event, RuntimeJournalEvent::AskAnswered { run: r, .. } if *r == run)
}

#[test]
fn resume_on_live_wait_journals_nothing_and_keeps_timer() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(84_060);
    let (mut shard, journal) = timer_due_regression_fixture(run)?;
    let timer = shard
        .pending_timer_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("live wait timer"))?;
    let before = journal.snapshot()?;
    let receipt = shard.handle_resume(run);
    proptest::prop_assert!(receipt.is_ok());
    proptest::prop_assert_eq!(journal.snapshot()?, before);
    proptest::prop_assert_eq!(shard.pending_timer_get(run), Some(timer));
    proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Resumable));
    Ok(())
}

#[test]
fn resume_on_open_ask_keeps_acknowledged_answer_authority() -> proptest::test_runner::TestCaseResult
{
    let run = RunId::new(84_061);
    crate::shard::helpers::timer::with_test_time(
        std::time::Instant::now(),
        Some(1_000),
        || -> proptest::test_runner::TestCaseResult {
            let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
            let shared: SharedRuntimeJournal = journal.clone();
            let mut shard = Shard::new_with_journal(small_config(), shared)?;
            shard.enqueue(ShardCommand::SubmitWithContracts {
                run,
                workflow: ask_workflow()
                    .ok_or_else(|| proptest::test_runner::TestCaseError::fail("ask workflow"))?,
                caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
                action_contracts: crate::shard::tests::test_fixtures::contracts_through(
                    ActionId::new(0),
                ),
            })?;
            proptest::prop_assert_eq!(shard.tick(), Ok(true));
            let ticket = shard
                .lookup_pending_ask_ticket(run, StepIdx::new(2))
                .ok_or_else(|| proptest::test_runner::TestCaseError::fail("ask ticket"))?;
            let answer = AskAnswer {
                ticket,
                answer_slot: SlotIdx::new(2),
                value: SlotValue::I64(42),
                taint: Taint::Clean,
                encoded_len: 0,
            };
            proptest::prop_assert!(shard.validate_pending_ask_answer(answer).is_ok());
            let _resumed = shard.handle_resume(run);
            shard.handle_ipc_ask_answer(answer)?;
            let events = journal.snapshot()?;
            proptest::prop_assert_eq!(
                resume_suspended_count_run_events(&events, run, resume_suspended_is_ask_answered),
                1
            );
            Ok(())
        },
    )
}

#[test]
fn due_wait_without_successor_fails_once_and_releases_timer()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(84_062);
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    shard.enqueue(ShardCommand::SubmitWithContracts {
        run,
        workflow: resume_suspended_wait_no_successor_workflow()
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("wait fixture"))?,
        caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
        action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(0)),
    })?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let timer = timer_due_regression_set_deadline(&mut shard, run, std::time::Instant::now())?;
    proptest::prop_assert_eq!(
        shard.handle_timer(run, timer.generation, timer.deadline, timer.kind),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.pending_timer_get(run), None);
    proptest::prop_assert!(shard.terminal_runs_contains(run));
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let events = journal.snapshot()?;
    proptest::prop_assert_eq!(
        resume_suspended_count_run_events(&events, run, resume_suspended_is_run_failed),
        1
    );
    Ok(())
}

fn resume_suspended_journaled_shard() -> Result<
    (
        Shard,
        std::sync::Arc<crate::journal::VolatileRuntimeJournal>,
    ),
    proptest::test_runner::TestCaseError,
> {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let shard = Shard::new_with_journal(small_config(), shared)?;
    Ok((shard, journal))
}

fn resume_suspended_submit_and_tick(
    shard: &mut Shard,
    run: RunId,
    workflow: vb_core::workflow::CompiledWorkflow,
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

/// Resume and return the outcome plus the journal writes that resume appended.
fn resume_suspended_resume(
    shard: &mut Shard,
    journal: &crate::journal::VolatileRuntimeJournal,
    run: RunId,
) -> Result<
    (
        Result<crate::shard::ResumeResult, crate::shard::ResumeError>,
        Vec<RuntimeJournalEvent>,
    ),
    proptest::test_runner::TestCaseError,
> {
    let before = journal.snapshot()?.len();
    let result = shard.handle_resume(run);
    let added = journal.snapshot()?.into_iter().skip(before).collect();
    Ok((result, added))
}

fn resume_suspended_outcome_label(
    result: &Result<crate::shard::ResumeResult, crate::shard::ResumeError>,
) -> &'static str {
    match result {
        Ok(receipt) => match receipt.status {
            crate::shard::ResumeStatus::Resumed => "Resumed",
            crate::shard::ResumeStatus::AlreadySuspended => "AlreadySuspended",
            crate::shard::ResumeStatus::AlreadyRunning => "AlreadyRunning",
        },
        Err(crate::shard::ResumeError::GateOpen { .. }) => "GateOpen",
        Err(_) => "Error",
    }
}

fn resume_suspended_boundary_label(shard: &Shard, run: RunId) -> &'static str {
    if shard.current_pending_ask_ticket(run).is_some() {
        return "Ask";
    }
    if shard.pending_action_get(run).is_some() {
        return "Action";
    }
    match shard.pending_timer_get(run) {
        Some(timer) if timer.kind == PendingTimerKind::Wait => "Wait",
        _ => "None",
    }
}

fn resume_suspended_flag(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

/// Rebuilds one fixture row: scenario|outcome|boundary|started|writes|ack|applied|consumed.
fn resume_suspended_line(
    scenario: &str,
    result: &Result<crate::shard::ResumeResult, crate::shard::ResumeError>,
    shard: &Shard,
    run: RunId,
    added: &[RuntimeJournalEvent],
    (ack, applied, consumed): (&str, bool, bool),
) -> String {
    let started = added
        .iter()
        .filter(
            |event| matches!(event, RuntimeJournalEvent::StepStarted { run: r, .. } if *r == run),
        )
        .count();
    format!(
        "{scenario}|{}|{}|{started}|{}|{ack}|{}|{}",
        resume_suspended_outcome_label(result),
        resume_suspended_boundary_label(shard, run),
        added.len(),
        resume_suspended_flag(applied),
        resume_suspended_flag(consumed),
    )
}

fn resume_suspended_replay_wait_live(
    run: RunId,
) -> Result<String, proptest::test_runner::TestCaseError> {
    let (mut shard, journal) = timer_due_regression_fixture(run)?;
    let (result, added) = resume_suspended_resume(&mut shard, &journal, run)?;
    Ok(resume_suspended_line(
        "wait-live",
        &result,
        &shard,
        run,
        &added,
        ("none", false, false),
    ))
}

fn resume_suspended_replay_action_live(
    run: RunId,
) -> Result<String, proptest::test_runner::TestCaseError> {
    let (mut shard, journal) = resume_suspended_journaled_shard()?;
    let workflow = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("action fixture"))?;
    shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
        run,
        workflow,
        caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
        action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(0)),
        inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
    })?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let ticket = shard.pending_action_get(run);
    proptest::prop_assert!(ticket.is_some());
    let (result, added) = resume_suspended_resume(&mut shard, &journal, run)?;
    proptest::prop_assert_eq!(shard.pending_action_get(run), ticket);
    Ok(resume_suspended_line(
        "action-live",
        &result,
        &shard,
        run,
        &added,
        ("none", false, false),
    ))
}

fn resume_suspended_replay_unarmed(
    run: RunId,
) -> Result<String, proptest::test_runner::TestCaseError> {
    let (mut shard, journal) = timer_due_regression_fixture(run)?;
    let _removed_timer = shard.pending_timer_remove(run);
    let (result, added) = resume_suspended_resume(&mut shard, &journal, run)?;
    Ok(resume_suspended_line(
        "unarmed",
        &result,
        &shard,
        run,
        &added,
        ("none", false, false),
    ))
}

fn resume_suspended_replay_gate_open(
    run: RunId,
) -> Result<String, proptest::test_runner::TestCaseError> {
    // One step per tick stops the run before its wait, so it has no boundary.
    let mut config = small_config();
    config.step_budget_per_tick = 1;
    let journal = std::sync::Arc::new(ResumeSuspendedGateJournal {
        accepted: crate::journal::VolatileRuntimeJournal::new(),
    });
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(config, shared)?;
    let workflow = wait_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("wait fixture"))?;
    resume_suspended_submit_and_tick(&mut shard, run, workflow)?;
    let open = recovery_test_open_gate(run, 77)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    shard.open_gate(open.gate, open.opened_at_ms, open.requester)?;
    let (result, added) = resume_suspended_resume(&mut shard, &journal.accepted, run)?;
    Ok(resume_suspended_line(
        "gate-open",
        &result,
        &shard,
        run,
        &added,
        ("none", false, false),
    ))
}

fn resume_suspended_replay_due_no_successor(
    run: RunId,
) -> Result<String, proptest::test_runner::TestCaseError> {
    let (mut shard, journal) = resume_suspended_journaled_shard()?;
    let workflow = resume_suspended_wait_no_successor_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("wait fixture"))?;
    resume_suspended_submit_and_tick(&mut shard, run, workflow)?;
    let timer = timer_due_regression_set_deadline(
        &mut shard,
        run,
        crate::shard::helpers::timer::monotonic_now(),
    )?;
    let (result, added) = resume_suspended_resume(&mut shard, &journal, run)?;
    let _fire = shard.handle_timer(run, timer.generation, timer.deadline, timer.kind);
    let consumed = shard.pending_timer_get(run).is_none();
    Ok(resume_suspended_line(
        "wait-due-no-successor",
        &result,
        &shard,
        run,
        &added,
        ("none", false, consumed),
    ))
}

fn resume_suspended_replay_ask(
    run: RunId,
    validated: bool,
) -> Result<String, proptest::test_runner::TestCaseError> {
    let (mut shard, journal) = resume_suspended_journaled_shard()?;
    let workflow =
        ask_workflow().ok_or_else(|| proptest::test_runner::TestCaseError::fail("ask workflow"))?;
    resume_suspended_submit_and_tick(&mut shard, run, workflow)?;
    let ticket = shard
        .lookup_pending_ask_ticket(run, StepIdx::new(2))
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("ask ticket"))?;
    let answer = AskAnswer {
        ticket,
        answer_slot: SlotIdx::new(2),
        value: SlotValue::I64(42),
        taint: Taint::Clean,
        encoded_len: 0,
    };
    if validated {
        proptest::prop_assert!(shard.validate_pending_ask_answer(answer).is_ok());
    }
    let (result, added) = resume_suspended_resume(&mut shard, &journal, run)?;
    let mut applied = false;
    if validated {
        shard.handle_ipc_ask_answer(answer)?;
        applied = journal
            .snapshot()?
            .iter()
            .any(|event| resume_suspended_is_ask_answered(event, run));
    }
    let (scenario, ack) = if validated {
        ("ask-validated", "acked")
    } else {
        ("ask-unvalidated", "none")
    };
    Ok(resume_suspended_line(
        scenario,
        &result,
        &shard,
        run,
        &added,
        (ack, applied, false),
    ))
}

#[test]
fn resume_while_suspended_replays_tlc_rows() -> proptest::test_runner::TestCaseResult {
    let origin = std::time::Instant::now();
    crate::shard::helpers::timer::with_test_time(
        origin,
        Some(1_000),
        || -> proptest::test_runner::TestCaseResult {
            let mut scenarios = std::collections::BTreeSet::new();
            for row in include_str!("../../../tests/fixtures/resume_while_suspended.txt").lines() {
                let scenario = row.split('|').next().unwrap_or_default();
                let run = RunId::new(84_070);
                let line = match scenario {
                    "wait-live" => resume_suspended_replay_wait_live(run)?,
                    "unarmed" => resume_suspended_replay_unarmed(run)?,
                    "gate-open" => resume_suspended_replay_gate_open(run)?,
                    "wait-due-no-successor" => resume_suspended_replay_due_no_successor(run)?,
                    "ask-validated" => resume_suspended_replay_ask(run, true)?,
                    "ask-unvalidated" => resume_suspended_replay_ask(run, false)?,
                    "action-live" => resume_suspended_replay_action_live(run)?,
                    other => {
                        return Err(proptest::test_runner::TestCaseError::fail(
                            other.to_string(),
                        ));
                    }
                };
                proptest::prop_assert_eq!(line.as_str(), row);
                scenarios.insert(scenario);
            }
            proptest::prop_assert_eq!(scenarios.len(), 7);
            Ok(())
        },
    )
}

/// Accepts strict gate opens and delegates every other write to a volatile journal.
struct ResumeSuspendedGateJournal {
    accepted: crate::journal::VolatileRuntimeJournal,
}

impl crate::journal::RuntimeJournal for ResumeSuspendedGateJournal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.accepted.durability_profile()
    }
    fn append(&self, event: RuntimeJournalEvent) -> crate::RuntimeResult<()> {
        self.accepted.append(event)
    }
    fn append_sequenced(
        &self,
        event: RuntimeJournalEvent,
        seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        self.accepted.append_sequenced(event, seq)
    }
    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        self.accepted.append_sequenced_batch(events, seq)
    }
    fn append_gate_opened_strict(
        &self,
        _gate: vb_core::manual_gate::ManualGate,
        _opened_at_ms: u64,
        _requester: vb_core::manual_gate::ApproverId,
        _seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        Ok(())
    }
    fn probe(&self) -> crate::RuntimeResult<()> {
        self.accepted.probe()
    }
}

fn resume_suspended_finish_only_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_result = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let finish_node = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("finish_only"),
        digest: WorkflowDigest::from_bytes([7; 32]),
        nodes: Box::from([set_result, finish_node]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(1)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

/// Accepts every write except a RunFailed row, which it refuses.
struct RefuseRunFailedJournal {
    accepted: crate::journal::VolatileRuntimeJournal,
}

impl crate::journal::RuntimeJournal for RefuseRunFailedJournal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.accepted.durability_profile()
    }
    fn append(&self, event: RuntimeJournalEvent) -> crate::RuntimeResult<()> {
        self.append_sequenced_batch(&[event], vb_storage::EventSeq::ZERO)
    }
    fn append_sequenced(
        &self,
        event: RuntimeJournalEvent,
        seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        self.append_sequenced_batch(&[event], seq)
    }
    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        if events
            .iter()
            .any(|event| matches!(event, RuntimeJournalEvent::RunFailed { .. }))
        {
            return Err(crate::RuntimeError::EncodeFailed);
        }
        self.accepted.append_sequenced_batch(events, seq)
    }
    fn append_gate_opened_strict(
        &self,
        _gate: vb_core::manual_gate::ManualGate,
        _opened_at_ms: u64,
        _requester: vb_core::manual_gate::ApproverId,
        _seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        Ok(())
    }
    fn probe(&self) -> crate::RuntimeResult<()> {
        self.accepted.probe()
    }
}

#[test]
fn due_wait_without_successor_does_not_stall_the_shard_tick()
-> proptest::test_runner::TestCaseResult {
    let stalled = RunId::new(84_064);
    let healthy = RunId::new(84_065);
    let (mut shard, _journal) = resume_suspended_journaled_shard()?;
    let wait = resume_suspended_wait_no_successor_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("wait fixture"))?;
    resume_suspended_submit_and_tick(&mut shard, stalled, wait)?;
    timer_due_regression_set_deadline(
        &mut shard,
        stalled,
        crate::shard::helpers::timer::monotonic_now(),
    )?;
    let finish = resume_suspended_finish_only_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("finish fixture"))?;
    shard.enqueue(ShardCommand::SubmitWithContracts {
        run: healthy,
        workflow: finish,
        caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
        action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(0)),
    })?;
    for _ in 0..4 {
        proptest::prop_assert_eq!(shard.tick(), Ok(true));
    }
    proptest::prop_assert!(shard.terminal_runs_contains(stalled));
    proptest::prop_assert_eq!(shard.pending_timer_get(stalled), None);
    proptest::prop_assert!(shard.terminal_runs_contains(healthy));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    Ok(())
}

#[test]
fn due_wait_without_successor_refused_failure_changes_nothing()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(84_066);
    let journal = std::sync::Arc::new(RefuseRunFailedJournal {
        accepted: crate::journal::VolatileRuntimeJournal::new(),
    });
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let wait = resume_suspended_wait_no_successor_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("wait fixture"))?;
    resume_suspended_submit_and_tick(&mut shard, run, wait)?;
    let timer = timer_due_regression_set_deadline(
        &mut shard,
        run,
        crate::shard::helpers::timer::monotonic_now(),
    )?;
    let state = shard.run_state_get(run).cloned();
    let seq = shard.journal_seq_get(run);
    let events = journal.accepted.snapshot()?;
    proptest::prop_assert!(
        shard
            .handle_timer(run, timer.generation, timer.deadline, timer.kind)
            .is_err()
    );
    proptest::prop_assert_eq!(shard.pending_timer_get(run), Some(timer));
    proptest::prop_assert_eq!(shard.run_state_get(run).cloned(), state);
    proptest::prop_assert_eq!(shard.journal_seq_get(run), seq);
    proptest::prop_assert_eq!(journal.accepted.snapshot()?, events);
    proptest::prop_assert!(!shard.terminal_runs_contains(run));
    Ok(())
}
