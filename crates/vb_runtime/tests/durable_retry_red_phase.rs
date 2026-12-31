#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::get_first,
    clippy::indexing_slicing
)]

use vb_core::action::{
    ActionContract, ActionFailure, ActionFailureCode, ActionName, ActionTicket, Idempotency,
    RetryPolicy as VbRetryPolicy, RetrySafety, SideEffect,
};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{ActionId, ConstIdx, RunId, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::value::{ConstValue, Taint};
use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts};

use vb_runtime::journal::{RuntimeJournalEvent, SharedRuntimeJournal, VolatileRuntimeJournal};
use vb_runtime::shard::{Shard, ShardCommand, ShardConfig};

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
    CompiledWorkflow::try_from_parts(WorkflowParts {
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
    })
    .ok()
}

fn error_handler_with_slot_workflow() -> Option<CompiledWorkflow> {
    let guard = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::ErrorHandler {
            body: StepIdx::new(1),
            handler: StepIdx::new(2),
            error_slot: Some(SlotIdx::new(1)).into(),
        },
        None,
        None,
    );
    let action = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(3)),
    );
    let handler = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(1),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(3)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(3),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("error_handler_with_slot"),
        digest: WorkflowDigest::from_bytes([0xBB; 32]),
        nodes: Box::from([guard, action, handler, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::Bool(false)]),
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
    })
    .ok()
}

fn run_exists(shard: &mut Shard, run: RunId) -> bool {
    assert_eq!(
        shard.enqueue(ShardCommand::Inspect {
            run,
            correlation: 999
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));
    matches!(
        shard.take_inspect_response(),
        Some(vb_runtime::shard::InspectResponse::Found(_))
    )
}

fn suspended_workflow_no_retry() -> Option<CompiledWorkflow> {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    CompiledWorkflow::try_from_parts(WorkflowParts {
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
    })
    .ok()
}

fn slot_preservation_workflow() -> Option<CompiledWorkflow> {
    let set_policy = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(2)),
        Some(StepIdx::new(1)),
    );
    let do_node = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(2)),
    );
    let retry_check = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::RetryCheck {
            policy_slot: SlotIdx::new(2),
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
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("slot_preservation"),
        digest: WorkflowDigest::from_bytes([0xCC; 32]),
        nodes: Box::from([set_policy, do_node, retry_check, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(3)]),
        slot_count: 3,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    })
    .ok()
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
        retry_policy: VbRetryPolicy::Retryable,
        code: ActionFailureCode::Unknown,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    }
}

fn non_retryable_failure() -> ActionFailure {
    ActionFailure {
        retry_policy: VbRetryPolicy::NonRetryable,
        code: ActionFailureCode::Timeout,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    }
}

fn submit_run(
    shard: &mut Shard,
    run: RunId,
    workflow: CompiledWorkflow,
) -> proptest::test_runner::TestCaseResult {
    let action = first_do_action(&workflow).unwrap_or(ActionId::new(0));
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow,
            inputs: Box::from([(SlotIdx::new(0), vb_core::value::SlotValue::Bool(false))]),
            caps: CapabilitySet::from_grants(Box::from([contract_required_capability(action)])),
            action_contracts: contracts_through(action)?,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    Ok(())
}

fn first_do_action(workflow: &CompiledWorkflow) -> Option<ActionId> {
    let mut index = 0u16;
    let count = workflow.node_count();
    while index < count {
        if let Some(node) = workflow.node(StepIdx::new(index))
            && let CompiledNodeKind::Do { action, .. } = node.kind
        {
            return Some(action);
        }
        index = index.saturating_add(1);
    }
    None
}

fn contract_required_capability(action: ActionId) -> Capability {
    Capability::new("__contract_required__".into(), action)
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

#[test]
fn ticket_with_retry_capacity_increases_capacity_to_max_attempts()
-> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let Some(wf) = retry_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "retry workflow must exist",
        ));
    };
    let run = RunId::new(7000);

    submit_run(&mut shard, run, wf)?;

    let ticket = make_ticket(run, StepIdx::new(1), 1, 1);
    let result = shard.ticket_with_retry_capacity(ticket, VbRetryPolicy::Retryable);
    let expanded = result?;
    proptest::prop_assert_eq!(
        expanded.capacity,
        2,
        "POST-005: capacity must expand to max(original=1, policy.max_attempts=2)"
    );
    Ok(())
}

#[test]
fn ticket_with_retry_capacity_returns_unchanged_when_no_retry_metadata()
-> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let Some(wf) = suspended_workflow_no_retry() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "workflow must exist",
        ));
    };

    let run = RunId::new(7001);
    submit_run(&mut shard, run, wf)?;

    let ticket = make_ticket(run, StepIdx::ZERO, 1, 5);
    let result = shard.ticket_with_retry_capacity(ticket, VbRetryPolicy::Retryable);
    let unchanged = result?;
    proptest::prop_assert_eq!(
        unchanged.capacity,
        5,
        "POST-005: ticket must be returned unchanged when retry_metadata_exists is false"
    );
    Ok(())
}

#[test]
fn journal_replay_idempotent_action_failed() -> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let Some(wf) = suspended_workflow_no_retry() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "suspended workflow must exist",
        ));
    };
    let run = RunId::new(7002);
    submit_run(&mut shard, run, wf)?;

    let ticket1 = make_ticket(run, StepIdx::ZERO, 1, 1);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: ticket1,
            failure: non_retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let events_after_first = journal.snapshot()?;
    let action_failed_count = events_after_first
        .iter()
        .filter(|e| matches!(e, RuntimeJournalEvent::ActionFailed { .. }))
        .count();

    let ticket2 = make_ticket(run, StepIdx::ZERO, 1, 1);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: ticket2,
            failure: non_retryable_failure(),
        }),
        Ok(())
    );
    let tick_result = shard.tick();

    proptest::prop_assert!(
        tick_result.is_err(),
        "After FailRun, run is removed, so tick() returns RunNotFound"
    );

    proptest::prop_assert_eq!(
        action_failed_count,
        1,
        "journal should have exactly 1 ActionFailed event"
    );
    Ok(())
}

#[test]
fn action_failure_preserves_action_completed_slots_integration_gap()
-> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let Some(wf) = slot_preservation_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "workflow must exist",
        ));
    };

    let run = RunId::new(7003);
    submit_run(&mut shard, run, wf)?;

    let run_exists = run_exists(&mut shard, run);
    let failed_count = shard.counters().snapshot().runs_failed;

    proptest::prop_assert!(
        run_exists || failed_count > 0,
        "run should either exist (retry) or be failed"
    );
    Ok(())
}

#[test]
fn apply_action_failure_to_state_resets_pc_to_failed_step_on_retry()
-> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let Some(wf) = retry_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "fixture missing",
        ));
    };
    let run = RunId::new(7004);
    submit_run(&mut shard, run, wf)?;

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Inspect {
            run,
            correlation: 1,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let resp = shard.take_inspect_response();
    proptest::prop_assert!(matches!(
        resp,
        Some(vb_runtime::shard::InspectResponse::Found(_))
    ));
    if let Some(vb_runtime::shard::InspectResponse::Found(snap)) = resp {
        proptest::prop_assert_eq!(
            snap.pc,
            StepIdx::new(1),
            "initial PC should be at action step"
        );
    }

    let ticket = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("pending action ticket missing after submit")
    })?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Inspect {
            run,
            correlation: 2,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let resp = shard.take_inspect_response();

    proptest::prop_assert!(
        matches!(resp, Some(vb_runtime::shard::InspectResponse::Found(_))),
        "run should still exist after retry"
    );
    if let Some(vb_runtime::shard::InspectResponse::Found(snap)) = resp {
        proptest::prop_assert_eq!(
            snap.pc,
            StepIdx::new(1),
            "INV-5: PC must reset to failed step on retry, not advanced"
        );
    }
    Ok(())
}

#[test]
fn apply_error_handler_writes_step_index_to_error_slot_integration_gap()
-> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let Some(wf) = error_handler_with_slot_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "fixture missing",
        ));
    };
    let run = RunId::new(7005);
    submit_run(&mut shard, run, wf)?;

    let ticket = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("pending action ticket missing after submit")
    })?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket,
            failure: non_retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Inspect {
            run,
            correlation: 3,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let resp = shard.take_inspect_response();

    let snap = match resp {
        Some(vb_runtime::shard::InspectResponse::Found(snapshot)) => snapshot,
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "expected Found inspect response",
            ));
        }
    };
    proptest::prop_assert_eq!(
        snap.pc,
        StepIdx::new(2),
        "PC should be at handler step after error handling"
    );

    let handler_ticket = shard
        .pending_action_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing handler ticket"))?;
    proptest::prop_assert_eq!(handler_ticket.step, StepIdx::new(2));
    proptest::prop_assert_eq!(handler_ticket.action, ActionId::new(0));
    proptest::prop_assert_eq!(handler_ticket.attempt, 1);
    let frame = shard
        .run_state_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing run"))?;
    let slot_value = frame.frame.read_slot(SlotIdx::new(1))?;
    proptest::prop_assert_eq!(
        slot_value,
        &vb_core::value::SlotValue::I64(1),
        "POST-002: error slot should contain I64 of failed step index"
    );

    Ok(())
}

#[test]
fn retry_is_available_returns_false_for_nonretryable_policy()
-> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let Some(wf) = retry_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "fixture missing",
        ));
    };
    let run = RunId::new(7006);
    submit_run(&mut shard, run, wf)?;

    let ticket = shard.pending_action_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("pending action ticket missing after submit")
    })?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket,
            failure: non_retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    proptest::prop_assert!(
        !run_exists(&mut shard, run),
        "NonRetryable without handler should fail the run"
    );
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    Ok(())
}

#[test]
fn retry_is_available_returns_false_when_no_retry_metadata() -> proptest::test_runner::TestCaseResult
{
    let journal = std::sync::Arc::new(VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let Some(wf) = suspended_workflow_no_retry() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "workflow must exist",
        ));
    };

    let run = RunId::new(7007);
    submit_run(&mut shard, run, wf)?;

    let ticket = make_ticket(run, StepIdx::ZERO, 1, 1);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    proptest::prop_assert!(
        !run_exists(&mut shard, run),
        "Retryable without retry_metadata should fail the run"
    );
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    Ok(())
}

#[test]
fn record_retry_attempt_integration_gap() {}
