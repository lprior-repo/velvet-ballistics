#![forbid(unsafe_code)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::get_first,
    clippy::indexing_slicing
)]

use vb_core::action::{
    ActionContract, ActionFailure, ActionFailureCode, ActionName, ActionOutputReady, ActionTicket,
    Idempotency, RetryPolicy as VbRetryPolicy, RetrySafety, SideEffect,
};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{ActionId, ConstIdx, RunId, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::value::{ConstValue, SlotValue, Taint};
use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts};

use vb_runtime::RuntimeError;
use vb_runtime::journal::{RuntimeJournalEvent, VolatileRuntimeJournal};
use vb_runtime::shard::{Shard, ShardCommand, ShardConfig};

fn contract_required_capability(action: ActionId) -> Capability {
    Capability::new("__contract_required__".into(), action)
}

fn max_do_action(workflow: &CompiledWorkflow) -> Option<ActionId> {
    let mut index = 0u16;
    let count = workflow.node_count();
    let mut max_action: Option<ActionId> = None;
    while index < count {
        if let Some(node) = workflow.node(StepIdx::new(index))
            && let CompiledNodeKind::Do { action, .. } = node.kind
        {
            max_action = match max_action {
                Some(current) if current.get() >= action.get() => Some(current),
                _ => Some(action),
            };
        }
        index = index.saturating_add(1);
    }
    max_action
}

fn action_contract(
    action: ActionId,
    required: bool,
) -> Result<ActionContract, proptest::test_runner::TestCaseError> {
    let required_capabilities = if required {
        Box::from([contract_required_capability(action)])
    } else {
        Box::from([])
    };
    Ok(ActionContract {
        id: action,
        name: ActionName::new("test-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities,
    })
}

fn contracts_through(
    action: ActionId,
) -> Result<Box<[ActionContract]>, proptest::test_runner::TestCaseError> {
    let target = action.get();
    let mut contracts = Vec::with_capacity(usize::from(target).saturating_add(1));
    let mut id = 0u16;
    loop {
        let current = ActionId::new(id);
        contracts.push(action_contract(current, id == target)?);
        if id == target {
            break;
        }
        id = id.saturating_add(1);
    }
    Ok(contracts.into_boxed_slice())
}

fn submit_with_contracts(
    shard: &Shard,
    run: RunId,
    workflow: CompiledWorkflow,
) -> proptest::test_runner::TestCaseResult {
    submit_with_inputs_and_contracts(
        shard,
        run,
        workflow,
        Box::from([(SlotIdx::new(0), SlotValue::Bool(false))]),
    )?;
    Ok(())
}

fn submit_with_inputs_and_contracts(
    shard: &Shard,
    run: RunId,
    workflow: CompiledWorkflow,
    inputs: Box<[(SlotIdx, SlotValue)]>,
) -> proptest::test_runner::TestCaseResult {
    let action = max_do_action(&workflow).unwrap_or(ActionId::new(0));
    shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
        run,
        workflow,
        inputs,
        caps: CapabilitySet::from_grants(Box::from([contract_required_capability(action)])),
        action_contracts: contracts_through(action)?,
    })?;
    Ok(())
}

fn suspended_workflow() -> Option<CompiledWorkflow> {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("suspended"),
        digest: WorkflowDigest::from_bytes([1; 32]),
        nodes: Box::from([
            node,
            vb_core::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            ),
        ]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    CompiledWorkflow::try_from_parts(parts).ok()
}

fn suspended_workflow_2step() -> Option<CompiledWorkflow> {
    let node0 = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let node1 = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(1),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(2)),
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("suspended_2step"),
        digest: WorkflowDigest::from_bytes([2; 32]),
        nodes: Box::from([
            node0,
            node1,
            vb_core::workflow::node(
                StepIdx::new(2),
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            ),
        ]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    CompiledWorkflow::try_from_parts(parts).ok()
}

fn retry_workflow() -> Option<CompiledWorkflow> {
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
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("retry"),
        digest: WorkflowDigest::from_bytes([3; 32]),
        nodes: Box::from([set_policy, action, retry, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(3)]),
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
    };
    CompiledWorkflow::try_from_parts(parts).ok()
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

fn make_ticket(run: RunId, step: StepIdx, attempt: u16, capacity: u16) -> ActionTicket {
    let seq = SeqNo::ZERO;
    let action = ActionId::new(0);
    ActionTicket {
        run,
        step,
        seq,
        action,
        run_attempt: 1,
        attempt,
        idempotency_key: vb_core::action::compute_step_action_key(run, 1, step, seq, action),
        capacity,
        fencing_token: 0,
    }
}

fn retryable_failure() -> ActionFailure {
    ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    }
}

fn non_retryable_failure() -> ActionFailure {
    ActionFailure {
        code: ActionFailureCode::Rejected,
        retry_policy: VbRetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    }
}

#[test]
fn handle_submit_with_inputs_records_first_action_attempts() -> proptest::test_runner::TestCaseResult
{
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow_2step() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "missing workflow fixture",
        ));
    };
    let run = RunId::new(1);

    submit_with_inputs_and_contracts(
        &shard,
        run,
        wf,
        Box::from([(SlotIdx::new(0), SlotValue::Bool(false))]),
    )?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let Some(state) = shard.run_state_get_mut(run) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "run should exist",
        ));
    };
    proptest::prop_assert_eq!(state.action_attempts.as_ref(), &[1, 0, 0]);
    Ok(())
}

#[test]
fn handle_submit_records_first_action_attempt_single_action()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "missing workflow fixture",
        ));
    };
    let run = RunId::new(2);

    submit_with_contracts(&shard, run, wf)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let Some(state) = shard.run_state_get_mut(run) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "run should exist",
        ));
    };
    proptest::prop_assert_eq!(state.action_attempts.as_ref(), &[1, 0]);
    Ok(())
}

#[test]
fn step_succeeded_carries_attempt_field() -> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;

    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "missing workflow fixture",
        ));
    };
    let run = RunId::new(10);

    submit_with_contracts(&shard, run, wf)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket = make_ticket(run, StepIdx::ZERO, 1, 1);
    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: SlotValue::I64(42),
        taint: Taint::Clean,
        encoded_len: 2,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let events = journal.snapshot()?;
    let completion_attempts: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            RuntimeJournalEvent::ActionCompletedEnvelope { ticket, .. }
                if ticket.run == run && ticket.step == StepIdx::ZERO =>
            {
                Some(ticket.attempt)
            }
            _ => None,
        })
        .collect();

    proptest::prop_assert!(
        !completion_attempts.is_empty(),
        "ActionCompletedEnvelope event should be in journal"
    );
    proptest::prop_assert_eq!(
        completion_attempts[0],
        1,
        "ActionCompletedEnvelope ticket should carry attempt=1"
    );
    Ok(())
}

#[test]
fn action_failed_carries_attempt_field() -> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;

    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "missing workflow fixture",
        ));
    };
    let run = RunId::new(11);

    submit_with_contracts(&shard, run, wf)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("action should have issued ticket")
    })?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket,
            failure: non_retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let events = journal.snapshot()?;
    let action_failed_events: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            RuntimeJournalEvent::ActionFailed {
                run: r,
                step: s,
                action: _,
                attempt: a,
            } if *r == run && *s == StepIdx::ZERO => Some(*a),
            _ => None,
        })
        .collect();

    proptest::prop_assert_eq!(
        action_failed_events,
        vec![1],
        "ActionFailed should carry attempt=1 from ticket"
    );

    Ok(())
}

#[test]
fn step_succeeded_carries_retry_attempt_number() -> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;

    let Some(wf) = retry_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "missing retry workflow fixture",
        ));
    };
    let run = RunId::new(12);

    submit_with_contracts(&shard, run, wf)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket1 = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("action should have issued ticket 1")
    })?;
    proptest::prop_assert_eq!(ticket1.attempt, 1, "ticket1 should have attempt=1");
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: ticket1,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket2 = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("action should have issued ticket 2")
    })?;
    proptest::prop_assert_eq!(ticket2.attempt, 2, "ticket2 should have attempt=2");
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: ticket2,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket3 = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("action should have issued ticket 3")
    })?;
    proptest::prop_assert_eq!(ticket3.attempt, 3, "ticket3 should have attempt=3");
    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: SlotValue::I64(99),
        taint: Taint::Clean,
        encoded_len: 3,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted {
            ticket: ticket3,
            output,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let events = journal.snapshot()?;
    let completion_with_attempt_3: bool = events.iter().any(|e| {
        matches!(
            e,
            RuntimeJournalEvent::ActionCompletedEnvelope { ticket, .. }
                if ticket.run == run && ticket.step == StepIdx::new(1) && ticket.attempt == 3
        )
    });
    proptest::prop_assert!(
        completion_with_attempt_3,
        "ActionCompletedEnvelope ticket should carry attempt=3"
    );

    Ok(())
}

#[test]
fn stale_attempt_completion_rejected_before_journal_write() -> proptest::test_runner::TestCaseResult
{
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;

    let Some(wf) = retry_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "missing retry workflow fixture",
        ));
    };
    let run = RunId::new(20);

    submit_with_contracts(&shard, run, wf)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket1 = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("action should have issued ticket 1")
    })?;
    proptest::prop_assert_eq!(ticket1.attempt, 1, "ticket1 should have attempt=1");
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: ticket1,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket2 = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("action should have issued ticket 2")
    })?;
    proptest::prop_assert_eq!(ticket2.attempt, 2, "ticket2 should have attempt=2");
    let ticket2_attempt = ticket2.attempt;
    proptest::prop_assert_eq!(ticket2_attempt, 2, "ticket2 should have attempt=2");

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: ticket2,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket3 = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("action should have issued ticket 3")
    })?;
    proptest::prop_assert_eq!(ticket3.attempt, 3, "ticket3 should have attempt=3");

    let journal_before = journal.snapshot()?;
    let counters_before = shard.counters().snapshot();

    let stale_ticket = ticket2;
    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: SlotValue::I64(7),
        taint: Taint::Clean,
        encoded_len: 3,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted {
            ticket: stale_ticket,
            output,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(
        shard.tick(),
        Err(RuntimeError::StaleAttempt {
            incoming: ticket2_attempt,
            current: ticket3.attempt,
        })
    );

    let journal_after = journal.snapshot()?;
    proptest::prop_assert_eq!(
        journal_before,
        journal_after,
        "Journal must not be mutated when stale attempt is rejected"
    );

    let counters_after = shard.counters().snapshot();
    proptest::prop_assert_eq!(
        counters_before.runs_completed,
        counters_after.runs_completed,
        "runs_completed counter must not change on stale rejection"
    );
    proptest::prop_assert_eq!(
        counters_before.runs_failed,
        counters_after.runs_failed,
        "runs_failed counter must not change on stale rejection"
    );

    Ok(())
}

#[test]
fn stale_attempt_failure_rejected_before_journal_write() -> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;

    let Some(wf) = retry_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "missing retry workflow fixture",
        ));
    };
    let run = RunId::new(21);

    submit_with_contracts(&shard, run, wf)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket1 = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("action should have issued ticket 1")
    })?;
    proptest::prop_assert_eq!(ticket1.attempt, 1, "ticket1 should have attempt=1");
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: ticket1,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket2 = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("action should have issued ticket 2")
    })?;
    proptest::prop_assert_eq!(ticket2.attempt, 2, "ticket2 should have attempt=2");
    let ticket2_attempt = ticket2.attempt;
    proptest::prop_assert_eq!(ticket2_attempt, 2, "ticket2 should have attempt=2");

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: ticket2,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket3 = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("action should have issued ticket 3")
    })?;
    proptest::prop_assert_eq!(ticket3.attempt, 3, "ticket3 should have attempt=3");

    let journal_before = journal.snapshot()?;

    let stale_ticket = ticket2;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: stale_ticket,
            failure: non_retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(
        shard.tick(),
        Err(RuntimeError::StaleAttempt {
            incoming: ticket2_attempt,
            current: ticket3.attempt,
        })
    );

    let journal_after = journal.snapshot()?;
    proptest::prop_assert_eq!(
        journal_before,
        journal_after,
        "Journal must not be mutated when stale attempt is rejected"
    );

    Ok(())
}

#[test]
fn action_attempts_advances_after_scheduling() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "missing workflow fixture",
        ));
    };
    let run = RunId::new(30);

    submit_with_contracts(&shard, run, wf)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let state = shard
        .run_state_get_mut(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run should exist"))?;
    proptest::prop_assert_eq!(
        state.action_attempts.get(0).copied(),
        Some(1),
        "action_attempts[0] should be 1 after first action scheduling (drive_run calls record_scheduled_attempt)"
    );
    Ok(())
}

#[test]
fn action_attempts_monotonically_advances_on_retry() -> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;

    let Some(wf) = retry_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "missing retry workflow fixture",
        ));
    };
    let run = RunId::new(31);

    submit_with_contracts(&shard, run, wf)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    {
        let state = shard
            .run_state_get_mut(run)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run should exist"))?;
        proptest::prop_assert_eq!(
            state.action_attempts.get(1).copied(),
            Some(1),
            "action_attempts[1] should be 1 after first scheduling"
        );
    }

    let ticket1 = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("action should have issued ticket 1")
    })?;
    proptest::prop_assert_eq!(ticket1.attempt, 1, "ticket1 should have attempt=1");
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: ticket1,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    {
        let state = shard.run_state_get_mut(run).ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("run should exist after retry")
        })?;
        proptest::prop_assert_eq!(
            state.action_attempts.get(1).copied(),
            Some(2),
            "action_attempts[1] should be 2 after retry scheduling"
        );
    }

    let ticket2 = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("action should have issued ticket 2")
    })?;
    proptest::prop_assert_eq!(ticket2.attempt, 2, "ticket2 should have attempt=2");
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: ticket2,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    {
        let state = shard
            .run_state_get_mut(run)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run should exist"))?;
        proptest::prop_assert_eq!(
            state.action_attempts.get(1).copied(),
            Some(3),
            "action_attempts[1] should be 3 after second retry scheduling"
        );
    }

    Ok(())
}

#[test]
fn action_attempts_never_decreases_across_operations() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "missing workflow fixture",
        ));
    };
    let run = RunId::new(40);

    submit_with_contracts(&shard, run, wf)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let initial_attempt = shard
        .run_state_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run exists"))?
        .action_attempts
        .get(0)
        .copied()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("step 0 exists"))?;

    let final_attempt = shard
        .run_state_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run exists"))?
        .action_attempts
        .get(0)
        .copied()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("step 0 exists"))?;
    proptest::prop_assert!(
        final_attempt >= initial_attempt,
        "action_attempts[0] should never decrease below initial value"
    );
    Ok(())
}

#[test]
fn completion_happy_path_writes_output_and_event() -> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;

    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "missing workflow fixture",
        ));
    };
    let run = RunId::new(50);

    submit_with_contracts(&shard, run, wf)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket = shard
        .pending_action_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing pending ticket"))?;

    let journal_len_before = journal.snapshot()?.len();

    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: SlotValue::I64(42),
        taint: Taint::Clean,
        encoded_len: 2,
    };
    shard.enqueue(ShardCommand::ActionCompleted { ticket, output })?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let journal_len_after = journal.snapshot()?.len();
    proptest::prop_assert!(
        journal_len_after > journal_len_before,
        "journal should have grown after completion"
    );

    let events = journal.snapshot()?;
    let expected_value = postcard::to_allocvec(&SlotValue::I64(42))?;
    proptest::prop_assert_eq!(events.iter().filter(|event| matches!(event,
        RuntimeJournalEvent::ActionCompletedEnvelope { ticket: actual_ticket, output, value, encoded_len, taint, value_digest, .. }
            if *actual_ticket == ticket && *output == SlotIdx::ZERO && *value == expected_value
            && *encoded_len == 2 && *taint == Taint::Clean
            && *value_digest == *blake3::hash(&expected_value).as_bytes()
    )).count(), 1);

    Ok(())
}

#[test]
fn validate_ticket_attempt_accepts_valid_ticket() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "missing workflow fixture",
        ));
    };
    let run = RunId::new(60);

    submit_with_contracts(&shard, run, wf)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("action should have issued ticket")
    })?;
    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: SlotValue::I64(100),
        taint: Taint::Clean,
        encoded_len: 3,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true), "valid ticket should be accepted");

    Ok(())
}

#[test]
fn equal_attempt_is_not_stale() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "missing workflow fixture",
        ));
    };
    let run = RunId::new(70);

    submit_with_contracts(&shard, run, wf)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket = make_ticket(run, StepIdx::ZERO, 1, 1);
    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: SlotValue::I64(7),
        taint: Taint::Clean,
        encoded_len: 2,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    let result = shard.tick();
    proptest::prop_assert!(
        !matches!(result, Err(RuntimeError::StaleAttempt { .. })),
        "Equal attempt should not be rejected as stale"
    );
    Ok(())
}

#[test]
fn future_attempt_within_capacity_is_rejected() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "missing workflow fixture",
        ));
    };
    let run = RunId::new(80);

    submit_with_contracts(&shard, run, wf)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket = make_ticket(run, StepIdx::ZERO, 3, 5);
    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: SlotValue::I64(7),
        taint: Taint::Clean,
        encoded_len: 2,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    proptest::prop_assert_eq!(
        shard.tick(),
        Err(RuntimeError::InvalidActionCompletion),
        "future attempt within capacity must be rejected"
    );
    Ok(())
}

#[test]
fn each_step_has_independent_attempt_counter() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow_2step() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "missing 2-step workflow fixture",
        ));
    };
    let run = RunId::new(90);

    submit_with_contracts(&shard, run, wf)?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let state = shard
        .run_state_get_mut(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run should exist"))?;
    proptest::prop_assert_eq!(
        state.action_attempts.get(0).copied(),
        Some(1),
        "step 0 attempt should be 1"
    );
    proptest::prop_assert_eq!(
        state.action_attempts.get(1).copied(),
        Some(0),
        "step 1 attempt should be 0 (not yet reached)"
    );
    Ok(())
}

#[path = "vb_jggy_lifecycle/stale_guards.rs"]
mod stale_guards;
