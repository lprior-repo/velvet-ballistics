fn ask_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_prompt = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let set_timeout = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(1),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(2)),
    );
    let ask = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::Ask {
            prompt: SlotIdx::ZERO,
            timeout_slot: Some(SlotIdx::new(1)).into(),
        },
        Some(vb_core::ids::SlotIdx::new(2)),
        Some(StepIdx::new(3)),
    );
    let resume = vb_core::workflow::node(
        StepIdx::new(3),
        CompiledNodeKind::AskResume {
            answer: SlotIdx::new(2),
        },
        None,
        Some(StepIdx::new(4)),
    );
    let finish_node = vb_core::workflow::node(
        StepIdx::new(4),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(2),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("ask_then_finish"),
        digest: WorkflowDigest::from_bytes([5; 32]),
        nodes: Box::from([set_prompt, set_timeout, ask, resume, finish_node]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([
            ConstValue::Symbol(vb_core::ids::SymbolId::new(1)),
            ConstValue::I64(10),
        ]),
        slot_count: 3,
        symbols_count: 2,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn small_config() -> ShardConfig {
    ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    }
}

fn make_ticket(run: RunId, step: StepIdx, attempt: u16) -> ActionTicket {
    let seq = SeqNo::ZERO;
    let action = ActionId::new(0);
    ActionTicket {
        run,
        step,
        seq,
        action,
        run_attempt: 1,
        attempt,
        idempotency_key: vb_core::action::compute_action_idempotency_key(run, 1, seq, action),
        capacity: 1,
        fencing_token: 0,
    }
}

fn pending_ticket(
    shard: &Shard,
    run: RunId,
    step: StepIdx,
    attempt: u16,
) -> Result<ActionTicket, proptest::test_runner::TestCaseError> {
    let Some(ticket) = shard.pending_action_get(run) else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "pending action ticket must exist for run {run:?}"
        )));
    };
    proptest::prop_assert_eq!(ticket.step, step);
    proptest::prop_assert_eq!(ticket.attempt, attempt);
    Ok(ticket)
}

fn non_retryable_failure() -> ActionFailure {
    ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    }
}

fn retryable_failure() -> ActionFailure {
    ActionFailure {
        retry_policy: VbRetryPolicy::Retryable,
        ..non_retryable_failure()
    }
}

fn require_workflow(
    name: &str,
    workflow: Option<vb_core::workflow::CompiledWorkflow>,
) -> Result<vb_core::workflow::CompiledWorkflow, String> {
    match workflow {
        Some(wf) => Ok(wf),
        None => Err(format!("{name} fixture workflow must compile")),
    }
}

fn require_snapshot(
    journal: &crate::journal::VolatileRuntimeJournal,
) -> Result<Vec<RuntimeJournalEvent>, String> {
    journal
        .snapshot()
        .map_err(|error| format!("journal snapshot failed: {error:?}"))
}

fn action_failed_count(events: &[RuntimeJournalEvent], run: RunId, step: StepIdx) -> usize {
    events
        .iter()
        .filter(|event| {
            matches!(
                event,
                RuntimeJournalEvent::ActionFailed { run: event_run, step: event_step, .. }
                    if *event_run == run && *event_step == step
            )
        })
        .count()
}

fn retry_workflow() -> Result<vb_core::workflow::CompiledWorkflow, String> {
    let set_policy = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let action = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(2)),
    );
    let retry = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::RetryCheck {
            policy_slot: SlotIdx::new(1),
            body: StepIdx::new(1),
            exhausted: StepIdx::new(3),
        },
        None,
        None,
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(3),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let workflow = vb_core::workflow::CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("retry"),
        digest: WorkflowDigest::from_bytes([8; 32]),
        nodes: Box::from([set_policy, action, retry, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(2)]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    });
    workflow.map_err(|error| format!("retry fixture workflow must compile: {error:?}"))
}

fn submit_run(
    shard: &mut Shard,
    run: RunId,
    workflow: CompiledWorkflow,
    inputs: &[(SlotIdx, SlotValue)],
) {
    let storage_journal = crate::journal::RuntimeJournal::storage_journal(shard.journal.as_ref());
    let (workflow, caps, action_contracts) = match storage_journal {
        Some(journal) => {
            shard.policy = vb_core::policy::RuntimePolicy::Journaled;
            let workflow = match honest_digest_workflow(workflow) {
                Ok(workflow) => workflow,
                Err(error) => {
                    assert!(false, "current workflow fixture must canonicalize: {error}");
                    return;
                }
            };
            let contracts = strict_submit_contracts();
            let accepted = vb_storage::submit_artifact_with_contracts(
                journal.as_ref(),
                &workflow,
                vb_core::policy::RuntimePolicy::Journaled,
                &contracts,
            );
            if let Err(error) = accepted {
                assert!(false, "current workflow artifact must persist: {error}");
                return;
            }
            (workflow, strict_submit_caps(), contracts)
        }
        None => (
            workflow,
            crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            crate::shard::tests::test_fixtures::contracts_through(ActionId::new(0)),
        ),
    };
    assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            inputs: inputs.into(),
            run,
            workflow,
            caps,
            action_contracts,
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));
}

fn enqueue_action_failure(
    shard: &mut Shard,
    run: RunId,
    step: StepIdx,
    attempt: u16,
) -> proptest::test_runner::TestCaseResult {
    let ticket = pending_ticket(shard, run, step, attempt)?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    Ok(())
}

fn event_position(events: &[RuntimeJournalEvent], expected: &RuntimeJournalEvent) -> Option<usize> {
    events.iter().position(|event| event == expected)
}

fn assert_event_order(
    events: &[RuntimeJournalEvent],
    first: RuntimeJournalEvent,
    second: RuntimeJournalEvent,
) {
    let first_position = event_position(events, &first);
    let second_position = event_position(events, &second);
    assert!(
        matches!((first_position, second_position), (Some(a), Some(b)) if a < b),
        "events out of order: {events:?}"
    );
}

fn assert_retry_exhaustion_journal(events: &[RuntimeJournalEvent], run: RunId) {
    assert_eq!(action_failed_count(events, run, StepIdx::new(1)), 2);
    assert_event_order(
        events,
        RuntimeJournalEvent::ActionFailed {
            run,
            step: StepIdx::new(1),
            action: ActionId::new(0),
            attempt: 1,
        },
        RuntimeJournalEvent::RunFailed { run, attempt: 1 },
    );
}

#[test]
fn submit_finished_workflow_completes_immediately() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(1);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_submitted, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    Ok(())
}
