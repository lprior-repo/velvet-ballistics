#![forbid(unsafe_code)]

use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
use vb_core::capability::CapabilitySet;
use vb_core::engine::StepBudget;
use vb_core::frame::{RunFrame, StepState};
use vb_core::ids::{ActionId, ConstIdx, RunId, SlotIdx, StepIdx, SymbolId, WorkflowDigest};
use vb_core::policy::RuntimePolicy;
use vb_core::value::{ConstValue, SlotValue};
use vb_core::value_store::ValueStore;
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node,
};
use vb_runtime::engine::{
    EvidenceCollector, EvidenceEvent, RetryPolicy, RuntimeSignal, drive_deterministic_full,
};
use vb_runtime::primitives::collect::CollectStates;
use vb_runtime::shard::{InspectResponse, ResumeError, Shard, ShardCommand, ShardConfig};

fn suspension_workflow(
    kind: CompiledNodeKind,
    slot_count: u16,
) -> Result<CompiledWorkflow, String> {
    let nodes: Box<[_]> = if matches!(kind, CompiledNodeKind::Do { .. }) {
        Box::new([
            vb_core::workflow::node(
                StepIdx::ZERO,
                kind,
                Some(SlotIdx::ZERO),
                Some(StepIdx::new(1)),
            ),
            vb_core::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            ),
        ])
    } else {
        Box::new([vb_core::workflow::node(StepIdx::ZERO, kind, None, None)])
    };
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::<str>::from("vb_5m8w_runtime_suspension"),
        digest: WorkflowDigest::from_bytes([0x8b; 32]),
        nodes,
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
        step_names: Box::new([]),
    })
    .map_err(|error| error.to_string())
}

fn const_then_finish_workflow(value: ConstValue) -> Result<CompiledWorkflow, String> {
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::<str>::from("vb_5m8w_runtime_completed_then_exhausted"),
        digest: WorkflowDigest::from_bytes([0x5e; 32]),
        nodes: vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                None,
            ),
        ]
        .into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: vec![value].into_boxed_slice(),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::new([]),
        step_names: Box::new([]),
    })
    .map_err(|error| error.to_string())
}

fn new_run(workflow: &CompiledWorkflow, run_id: u64) -> Result<RunFrame, String> {
    RunFrame::new(
        RunId::new(run_id),
        workflow.entry(),
        workflow.node_count(),
        workflow.slot_count(),
    )
    .map_err(|error| error.to_string())
}

fn drive_with_evidence(
    workflow: &CompiledWorkflow,
    run: &mut RunFrame,
    budget: &mut StepBudget,
    store: &mut ValueStore,
    evidence: &mut EvidenceCollector,
) -> Result<RuntimeSignal, String> {
    let mut collect_states = CollectStates::new();
    drive_deterministic_full(
        workflow,
        run,
        budget,
        store,
        &[],
        RetryPolicy::NEVER,
        evidence,
        &mut collect_states,
        &CapabilitySet::empty(),
        1,
    )
    .map_err(|error| error.to_string())
}

fn drive_with_contracts(
    workflow: &CompiledWorkflow,
    run: &mut RunFrame,
    budget: &mut StepBudget,
    store: &mut ValueStore,
    evidence: &mut EvidenceCollector,
    action_contracts: &[ActionContract],
) -> Result<RuntimeSignal, String> {
    let mut collect_states = CollectStates::new();
    drive_deterministic_full(
        workflow,
        run,
        budget,
        store,
        action_contracts,
        RetryPolicy::NEVER,
        evidence,
        &mut collect_states,
        &CapabilitySet::empty(),
        1,
    )
    .map_err(|error| error.to_string())
}

fn action_contract(action: ActionId) -> Result<ActionContract, String> {
    Ok(ActionContract {
        id: action,
        name: ActionName::new("test-action").map_err(|error| error.to_string())?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    })
}

#[test]
fn given_zero_budget_when_drive_runs_then_no_step_started_or_succeeded_evidence()
-> proptest::test_runner::TestCaseResult {
    let workflow = const_then_finish_workflow(ConstValue::I64(10))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut run = new_run(&workflow, 5801).map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut store = ValueStore::new();
    let mut budget = StepBudget::new(0);
    let mut evidence = EvidenceCollector::new();

    let signal = drive_with_evidence(&workflow, &mut run, &mut budget, &mut store, &mut evidence)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let events = evidence.drain();

    proptest::prop_assert_eq!(signal, RuntimeSignal::StepBudgetExhausted);
    proptest::prop_assert_eq!(events, Vec::<EvidenceEvent>::new());
    proptest::prop_assert_eq!(run.pc(), StepIdx::new(0));
    proptest::prop_assert_eq!(run.executed(), 0);
    proptest::prop_assert_eq!(run.step_state(StepIdx::new(0)), Ok(StepState::Pending));
    Ok(())
}

#[test]
fn given_one_step_completed_when_next_budget_exhausts_then_completed_step_remains_succeeded()
-> proptest::test_runner::TestCaseResult {
    let workflow = const_then_finish_workflow(ConstValue::I64(77))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut run = new_run(&workflow, 5802).map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut store = ValueStore::new();
    let mut positive_budget = StepBudget::new(1);
    let mut first_evidence = EvidenceCollector::new();

    let first_signal = drive_with_evidence(
        &workflow,
        &mut run,
        &mut positive_budget,
        &mut store,
        &mut first_evidence,
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(first_signal, RuntimeSignal::StepBudgetExhausted);
    proptest::prop_assert_eq!(run.pc(), StepIdx::new(1));
    proptest::prop_assert_eq!(run.executed(), 1);
    proptest::prop_assert_eq!(run.step_state(StepIdx::new(0)), Ok(StepState::Succeeded));
    proptest::prop_assert_eq!(
        run.read_slot(SlotIdx::new(0)).copied(),
        Ok(SlotValue::I64(77))
    );

    let mut zero_budget = StepBudget::new(0);
    let mut second_evidence = EvidenceCollector::new();
    let second_signal = drive_with_evidence(
        &workflow,
        &mut run,
        &mut zero_budget,
        &mut store,
        &mut second_evidence,
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;

    proptest::prop_assert_eq!(second_signal, RuntimeSignal::StepBudgetExhausted);
    proptest::prop_assert_eq!(second_evidence.drain(), Vec::<EvidenceEvent>::new());
    proptest::prop_assert_eq!(run.pc(), StepIdx::new(1));
    proptest::prop_assert_eq!(run.executed(), 1);
    proptest::prop_assert_eq!(run.step_state(StepIdx::new(0)), Ok(StepState::Succeeded));
    proptest::prop_assert_eq!(run.step_state(StepIdx::new(1)), Ok(StepState::Pending));
    proptest::prop_assert_eq!(
        run.read_slot(SlotIdx::new(0)).copied(),
        Ok(SlotValue::I64(77))
    );
    Ok(())
}

#[test]
fn given_action_wait_or_ask_suspension_when_drive_returns_then_signal_is_not_step_budget_exhausted_and_no_false_success()
-> proptest::test_runner::TestCaseResult {
    let scenarios = [
        (
            "wait_until",
            suspension_workflow(
                CompiledNodeKind::WaitUntil {
                    deadline_slot: SlotIdx::new(0),
                },
                1,
            )
            .map_err(proptest::test_runner::TestCaseError::fail)?,
            RuntimeSignal::AwaitingWait,
            StepState::Waiting,
            SlotValue::I64(1),
        ),
        (
            "wait_event",
            suspension_workflow(
                CompiledNodeKind::WaitEvent {
                    event: SlotIdx::new(0),
                    timeout_slot: None.into(),
                },
                1,
            )
            .map_err(proptest::test_runner::TestCaseError::fail)?,
            RuntimeSignal::AwaitingWait,
            StepState::Waiting,
            SlotValue::I64(1),
        ),
        (
            "ask",
            suspension_workflow(
                CompiledNodeKind::Ask {
                    prompt: SlotIdx::new(0),
                    timeout_slot: None.into(),
                },
                1,
            )
            .map_err(proptest::test_runner::TestCaseError::fail)?,
            RuntimeSignal::AwaitingAsk,
            StepState::Asking,
            SlotValue::Symbol(SymbolId::new(1)),
        ),
    ];

    for (name, workflow, expected_signal, expected_state, input) in scenarios {
        let mut run =
            new_run(&workflow, 5900).map_err(proptest::test_runner::TestCaseError::fail)?;
        run.write_slot(SlotIdx::new(0), input)?;
        let mut store = ValueStore::new();
        let mut budget = StepBudget::new(1);
        let mut evidence = EvidenceCollector::new();

        let signal =
            drive_with_evidence(&workflow, &mut run, &mut budget, &mut store, &mut evidence)
                .map_err(proptest::test_runner::TestCaseError::fail)?;
        let events = evidence.drain();
        let succeeded_count = events
            .iter()
            .filter(|event| matches!(event, EvidenceEvent::StepSucceeded { .. }))
            .count();
        let slot_written_count = events
            .iter()
            .filter(|event| matches!(event, EvidenceEvent::SlotWritten { .. }))
            .count();

        proptest::prop_assert_eq!(
            signal,
            expected_signal,
            "{}",
            format_args!("scenario {name} signal mismatch")
        );
        proptest::prop_assert_eq!(
            run.step_state(StepIdx::new(0)),
            Ok(expected_state),
            "{}",
            format_args!("scenario {name} state mismatch")
        );
        proptest::prop_assert_eq!(
            succeeded_count,
            0,
            "{}",
            format_args!("scenario {name} must not emit StepSucceeded")
        );
        proptest::prop_assert_eq!(
            slot_written_count,
            0,
            "{}",
            format_args!("scenario {name} must not emit SlotWritten")
        );
    }
    Ok(())
}

#[test]
fn given_action_suspension_when_drive_returns_then_signal_is_awaiting_action_and_no_false_success()
-> proptest::test_runner::TestCaseResult {
    let action = ActionId::new(0);
    let workflow = suspension_workflow(
        CompiledNodeKind::Do {
            action,
            input: SlotIdx::new(0),
        },
        1,
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut run = new_run(&workflow, 5901).map_err(proptest::test_runner::TestCaseError::fail)?;
    run.write_slot(SlotIdx::new(0), SlotValue::Bool(false))?;
    let mut store = ValueStore::new();
    let mut budget = StepBudget::new(1);
    let mut evidence = EvidenceCollector::new();
    let contracts = [action_contract(action).map_err(proptest::test_runner::TestCaseError::fail)?];

    let signal = drive_with_contracts(
        &workflow,
        &mut run,
        &mut budget,
        &mut store,
        &mut evidence,
        &contracts,
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let events = evidence.drain();
    let started_count = events
        .iter()
        .filter(|event| matches!(event, EvidenceEvent::StepStarted { .. }))
        .count();
    let succeeded_count = events
        .iter()
        .filter(|event| matches!(event, EvidenceEvent::StepSucceeded { .. }))
        .count();
    let slot_written_count = events
        .iter()
        .filter(|event| matches!(event, EvidenceEvent::SlotWritten { .. }))
        .count();

    match signal {
        RuntimeSignal::AwaitingAction(ticket) => {
            proptest::prop_assert_eq!(ticket.run, RunId::new(5901));
            proptest::prop_assert_eq!(ticket.step, StepIdx::new(0));
            proptest::prop_assert_eq!(ticket.action, action);
            proptest::prop_assert_eq!(ticket.attempt, 1);
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected AwaitingAction, got {other:?}"
            )));
        }
    }
    proptest::prop_assert_eq!(run.step_state(StepIdx::new(0)), Ok(StepState::Running));
    proptest::prop_assert_eq!(started_count, 1);
    proptest::prop_assert_eq!(succeeded_count, 0);
    proptest::prop_assert_eq!(slot_written_count, 0);
    proptest::prop_assert_eq!(budget.remaining(), 0);
    Ok(())
}

#[test]
fn given_runtime_step_budget_exhausted_when_apply_drive_result_then_run_is_kept_and_drive_continue_emitted()
-> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 8,
        trace_capacity: 8,
        step_budget_per_tick: 0,
        max_active_runs: 8,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    };
    let mut shard = Shard::new(config)?;
    let run = RunId::new(5810);
    let workflow = const_then_finish_workflow(ConstValue::I64(33))
        .map_err(proptest::test_runner::TestCaseError::fail)?;

    shard.enqueue(ShardCommand::Submit {
        run,
        workflow,
        caps: CapabilitySet::empty(),
    })?;
    let keep_running = shard.tick()?;
    let snapshot = shard.snapshot_run(run, 44);

    proptest::prop_assert_eq!(keep_running, true);
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    match snapshot {
        InspectResponse::Found(found) => {
            proptest::prop_assert_eq!(found.run, run);
            proptest::prop_assert_eq!(found.correlation, 44);
            proptest::prop_assert_eq!(found.pc, StepIdx::new(0));
            proptest::prop_assert_eq!(found.executed, 0);
        }
        InspectResponse::NotFound { .. } => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "budget-exhausted run was removed",
            ));
        }
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "unexpected inspect response variant",
            ));
        }
    }
    Ok(())
}

#[test]
fn given_terminal_run_when_resume_attempted_then_invalid_resume_error()
-> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 8,
        trace_capacity: 8,
        step_budget_per_tick: 8,
        max_active_runs: 8,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    };
    let mut shard = Shard::new(config)?;
    let run = RunId::new(5811);
    let workflow = const_then_finish_workflow(ConstValue::I64(34))
        .map_err(proptest::test_runner::TestCaseError::fail)?;

    shard.enqueue(ShardCommand::Submit {
        run,
        workflow,
        caps: CapabilitySet::empty(),
    })?;
    let keep_running = shard.tick()?;
    let snapshot = shard.snapshot_run(run, 45);
    let resume_result = shard.handle_resume(run);

    proptest::prop_assert_eq!(keep_running, true);
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    proptest::prop_assert_eq!(
        snapshot,
        InspectResponse::NotFound {
            run,
            correlation: 45,
        }
    );
    proptest::prop_assert_eq!(
        resume_result,
        Err(ResumeError::RunIdNotFound { run_id: run })
    );
    Ok(())
}
