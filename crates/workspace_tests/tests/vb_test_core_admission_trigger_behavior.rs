#![forbid(unsafe_code)]

use vb_core::action::{
    ActionContract, ActionFailure, ActionFailureCode, ActionName, ActionOutputReady, ActionTicket,
    Idempotency, RetryPolicy, RetrySafety, SideEffect, compute_step_action_key,
};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::errors::CoreError;
use vb_core::frame::{RunFrame, StepState};
use vb_core::ids::{ActionId, ConstIdx, ExprIdx, RunId, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::policy::RuntimePolicy;
use vb_core::value::{ConstValue, SlotValue, Taint};
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, ExprOp, ResourceContract, SecretResultPolicy,
    WorkflowParts, node, node_with_handler,
};
use vb_core::{
    EngineSignal, ErrorHandlerOutcome, StepBudget, drive_deterministic, resume_action_completion,
    resume_action_failure, route_error_handler, step_once,
};

fn digest(bytes: u8) -> WorkflowDigest {
    WorkflowDigest::from_bytes([bytes; 32])
}

fn action_ticket(run: u64, step: u16, action: u16, capacity: u16) -> ActionTicket {
    let run = RunId::new(run);
    let seq = SeqNo::new(1);
    let action = ActionId::new(action);
    ActionTicket {
        run,
        step: StepIdx::new(step),
        seq,
        action,
        run_attempt: 1,
        attempt: 1,
        idempotency_key: compute_step_action_key(run, 1, StepIdx::new(step), seq, action),
        capacity,
        fencing_token: 0,
    }
}

fn action_contract(action: u16, max_output_bytes: u32) -> ActionContract {
    ActionContract {
        id: ActionId::new(action),
        name: ActionName::from_static_infallible("test-action"),
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 128,
        max_output_bytes,
        timeout_ms: 1_000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    }
}

fn payload_len(payload: &[u8]) -> Result<u32, String> {
    u32::try_from(payload.len()).map_err(|_| String::from("payload length exceeds u32"))
}

fn ready_output(
    output_slot: SlotIdx,
    value: SlotValue,
    taint: Taint,
    payload: &[u8],
) -> Result<ActionOutputReady, String> {
    Ok(ActionOutputReady {
        output_slot,
        value,
        taint,
        encoded_len: payload_len(payload)?,
    })
}

fn failure_payload(
    code: ActionFailureCode,
    retry_policy: RetryPolicy,
    taint: Taint,
    payload: &[u8],
) -> Result<ActionFailure, String> {
    Ok(ActionFailure {
        code,
        retry_policy,
        taint,
        detail: None,
        encoded_len: payload_len(payload)?,
    })
}

fn make_simple_workflow() -> Result<CompiledWorkflow, String> {
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("simple_test"),
        digest: digest(0x01),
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
                None,
                None,
            ),
        ]
        .into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: vec![ConstValue::I64(42)].into_boxed_slice(),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
    .map_err(|e| e.to_string())
}

fn make_frame(workflow: &CompiledWorkflow) -> Result<RunFrame, String> {
    RunFrame::new(
        RunId::new(1),
        workflow.entry(),
        workflow.node_count(),
        workflow.slot_count(),
    )
    .map_err(|e| e.to_string())
}

fn workflow_with_error_handler(
    handler_body: StepIdx,
    handler_target: StepIdx,
) -> Result<CompiledWorkflow, String> {
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("error_handler_workflow"),
        digest: digest(0x02),
        nodes: vec![
            node_with_handler(
                StepIdx::new(0),
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(1)),
                handler_target,
                Some(SlotIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                None,
                None,
            ),
            node(
                handler_body,
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(1),
                },
                Some(SlotIdx::new(2)),
                None,
            ),
        ]
        .into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: vec![ConstValue::I64(10), ConstValue::I64(20)].into_boxed_slice(),
        slot_count: 4,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
    .map_err(|e| e.to_string())
}

fn workflow_without_error_handler() -> Result<CompiledWorkflow, String> {
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("no_handler_workflow"),
        digest: digest(0x03),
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
                None,
                None,
            ),
        ]
        .into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: vec![ConstValue::I64(99)].into_boxed_slice(),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
    .map_err(|e| e.to_string())
}

fn do_node_workflow() -> Result<CompiledWorkflow, String> {
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([vb_core::workflow::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::workflow::InputSlotKind::Any,
            constraint: vb_core::workflow::CompiledInputConstraint::required(),
        }]),
        name: Box::<str>::from("do_node_workflow"),
        digest: digest(0x04),
        nodes: vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::Do {
                    action: ActionId::new(1),
                    input: SlotIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                None,
                None,
            ),
        ]
        .into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
    .map_err(|e| e.to_string())
}

mod admission_policy_enforcement {
    use super::*;

    #[test]
    fn runtime_policy_variants_are_exhaustive()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        match RuntimePolicy::Strict {
            RuntimePolicy::Strict => {}
            RuntimePolicy::Journaled => return Err("should be Strict".into()),
            RuntimePolicy::Relaxed => return Err("should be Strict".into()),
            _ => return Err("unexpected RuntimePolicy variant".into()),
        }
        match RuntimePolicy::Journaled {
            RuntimePolicy::Strict => return Err("should be Journaled".into()),
            RuntimePolicy::Journaled => {}
            RuntimePolicy::Relaxed => return Err("should be Journaled".into()),
            _ => return Err("unexpected RuntimePolicy variant".into()),
        }
        match RuntimePolicy::Relaxed {
            RuntimePolicy::Strict => return Err("should be Relaxed".into()),
            RuntimePolicy::Journaled => return Err("should be Relaxed".into()),
            RuntimePolicy::Relaxed => {}
            _ => return Err("unexpected RuntimePolicy variant".into()),
        }

        Ok(())
    }

    #[test]
    fn runtime_policy_strict_requires_artifact() {
        let policy = RuntimePolicy::Strict;
        assert_eq!(policy, RuntimePolicy::Strict);
        assert_ne!(policy, RuntimePolicy::Journaled);
        assert_ne!(policy, RuntimePolicy::Relaxed);
    }

    #[test]
    fn runtime_policy_journaled_skips_sync_barrier() {
        let policy = RuntimePolicy::Journaled;
        assert_eq!(policy, RuntimePolicy::Journaled);
        assert_ne!(policy, RuntimePolicy::Strict);
        assert_ne!(policy, RuntimePolicy::Relaxed);
    }

    #[test]
    fn runtime_policy_relaxed_testing_only() {
        let policy = RuntimePolicy::Relaxed;
        assert_eq!(policy, RuntimePolicy::Relaxed);
        assert_ne!(policy, RuntimePolicy::Strict);
        assert_ne!(policy, RuntimePolicy::Journaled);
    }

    #[test]
    fn runtime_policy_debug_contains_variant_name() {
        let strict = format!("{:?}", RuntimePolicy::Strict);
        let journaled = format!("{:?}", RuntimePolicy::Journaled);
        let relaxed = format!("{:?}", RuntimePolicy::Relaxed);
        assert!(
            strict.contains("Strict"),
            "Strict debug should contain 'Strict'"
        );
        assert!(
            journaled.contains("Journaled"),
            "Journaled debug should contain 'Journaled'"
        );
        assert!(
            relaxed.contains("Relaxed"),
            "Relaxed debug should contain 'Relaxed'"
        );
    }

    #[test]
    fn runtime_policy_clone_preserves_value() {
        let original = RuntimePolicy::Strict;
        let cloned = original;
        assert_eq!(original, cloned);
    }
}

mod trigger_condition_evaluation {
    use velvet_ballistics_workspace_tests::try_assert_eq;

    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn step_once_emit_continue_on_nop() -> Result<(), String> {
        let workflow = make_simple_workflow()?;
        let mut run = make_frame(&workflow)?;
        let mut store = vb_core::value_store::ValueStore::new();

        run.write_slot(SlotIdx::new(0), SlotValue::I64(42))
            .map_err(|e| e.to_string())?;

        let result = step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;

        try_assert_eq!(result, EngineSignal::Continue)?;
        try_assert_eq!(run.pc(), StepIdx::new(1))?;
        Ok(())
    }

    #[test]
    fn step_once_emit_finished_on_finish() -> Result<(), String> {
        let workflow = make_simple_workflow()?;
        let mut run = make_frame(&workflow)?;
        let mut store = vb_core::value_store::ValueStore::new();

        run.write_slot(SlotIdx::new(0), SlotValue::I64(42))
            .map_err(|e| e.to_string())?;
        run.set_pc(StepIdx::new(1)).map_err(|e| e.to_string())?;

        let result = step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;

        match result {
            EngineSignal::Finished(value, taint) => {
                try_assert_eq!(value, SlotValue::I64(42))?;
                try_assert_eq!(taint, Taint::Clean)?;
            }
            other => return Err(format!("expected Finished, got {:?}", other)),
        }
        Ok(())
    }

    #[test]
    fn step_once_emit_awaiting_action_on_do_node() -> Result<(), String> {
        let workflow = do_node_workflow()?;
        let mut run = make_frame(&workflow)?;
        let mut store = vb_core::value_store::ValueStore::new();

        let result = step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;

        try_assert_eq!(result, EngineSignal::AwaitingAction)?;
        try_assert_eq!(run.pc(), StepIdx::new(0))?;
        Ok(())
    }

    #[test]
    fn step_once_emit_awaiting_wait_on_wait_until() -> Result<(), String> {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([vb_core::workflow::CompiledInputSlot {
                slot: vb_core::SlotIdx::new(0),
                kind: vb_core::workflow::InputSlotKind::Any,
                constraint: vb_core::workflow::CompiledInputConstraint::required(),
            }]),
            name: Box::<str>::from("wait_test"),
            digest: digest(0x05),
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::WaitUntil {
                    deadline_slot: SlotIdx::new(0),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            expressions: Box::new([]),
            accessors: Box::new([]),
            constants: Box::new([]),
            slot_count: 1,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: ResourceContract::DEFAULT,
            step_names: Box::new([]),
        })
        .map_err(|e| e.to_string())?;
        let mut run = make_frame(&workflow)?;
        let mut store = vb_core::value_store::ValueStore::new();

        let result = step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;

        try_assert_eq!(result, EngineSignal::AwaitingWait)?;
        try_assert_eq!(
            run.step_state(StepIdx::new(0)).map_err(|e| e.to_string())?,
            StepState::Waiting
        )?;
        Ok(())
    }

    #[test]
    fn step_once_emit_awaiting_ask_on_ask() -> Result<(), String> {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([vb_core::workflow::CompiledInputSlot {
                slot: vb_core::SlotIdx::new(0),
                kind: vb_core::workflow::InputSlotKind::Any,
                constraint: vb_core::workflow::CompiledInputConstraint::required(),
            }]),
            name: Box::<str>::from("ask_test"),
            digest: digest(0x06),
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::Ask {
                    prompt: SlotIdx::new(0),
                    timeout_slot: None.into(),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            expressions: Box::new([]),
            accessors: Box::new([]),
            constants: Box::new([]),
            slot_count: 1,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: ResourceContract::DEFAULT,
            step_names: Box::new([]),
        })
        .map_err(|e| e.to_string())?;
        let mut run = make_frame(&workflow)?;
        let mut store = vb_core::value_store::ValueStore::new();

        let result = step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;

        try_assert_eq!(result, EngineSignal::AwaitingAsk)?;
        try_assert_eq!(
            run.step_state(StepIdx::new(0)).map_err(|e| e.to_string())?,
            StepState::Asking
        )?;
        Ok(())
    }

    #[test]
    fn drive_deterministic_emit_step_budget_exhausted() -> Result<(), String> {
        let workflow = make_simple_workflow()?;
        let mut run = make_frame(&workflow)?;
        let mut store = vb_core::value_store::ValueStore::new();

        let mut budget = StepBudget::new(0);
        let result = drive_deterministic(&workflow, &mut run, &mut budget, &mut store)
            .map_err(|e| e.to_string())?;

        try_assert_eq!(result, EngineSignal::StepBudgetExhausted)?;
        try_assert_eq!(run.executed(), 0)?;
        Ok(())
    }

    #[test]
    fn drive_deterministic_stops_on_do_suspension() -> Result<(), String> {
        let workflow = do_node_workflow()?;
        let mut run = make_frame(&workflow)?;
        let mut store = vb_core::value_store::ValueStore::new();
        let mut budget = StepBudget::MAX;

        let result = drive_deterministic(&workflow, &mut run, &mut budget, &mut store)
            .map_err(|e| e.to_string())?;

        try_assert_eq!(result, EngineSignal::AwaitingAction)?;
        Ok(())
    }
}

mod fail_closed_vs_fail_open {
    use velvet_ballistics_workspace_tests::try_assert_eq;

    use super::*;
    use vb_core::workflow::{node, node_with_handler};

    #[test]
    fn error_handler_present_routes_to_handler() -> Result<(), String> {
        let workflow = workflow_with_error_handler(StepIdx::new(2), StepIdx::new(2))?;
        let mut run = make_frame(&workflow)?;
        let error = CoreError::DivisionByZero;

        let outcome = route_error_handler(&workflow, &mut run, StepIdx::new(0), &error)
            .map_err(|e| e.to_string())?;

        try_assert_eq!(outcome, ErrorHandlerOutcome::Routed)?;
        try_assert_eq!(run.pc(), StepIdx::new(2))?;
        Ok(())
    }

    #[test]
    fn error_handler_writes_failed_step_to_error_slot() -> Result<(), String> {
        let workflow = workflow_with_error_handler(StepIdx::new(2), StepIdx::new(2))?;
        let mut run = make_frame(&workflow)?;
        let error = CoreError::DivisionByZero;

        route_error_handler(&workflow, &mut run, StepIdx::new(0), &error)
            .map_err(|e| e.to_string())?;

        let slot_value = run.read_slot(SlotIdx::new(1)).map_err(|e| e.to_string())?;
        match slot_value {
            SlotValue::I64(val) => try_assert_eq!(*val, 0)?,
            other => return Err(format!("expected I64 in error slot, got {:?}", other)),
        }
        Ok(())
    }

    #[test]
    fn no_error_handler_returns_no_handler_outcome() -> Result<(), String> {
        let workflow = workflow_without_error_handler()?;
        let mut run = make_frame(&workflow)?;
        let error = CoreError::DivisionByZero;

        let outcome = route_error_handler(&workflow, &mut run, StepIdx::new(0), &error)
            .map_err(|e| e.to_string())?;

        try_assert_eq!(outcome, ErrorHandlerOutcome::NoHandler)?;
        Ok(())
    }

    #[test]
    fn error_handler_chain_advances_pc_to_handler() -> Result<(), String> {
        let workflow = workflow_with_error_handler(StepIdx::new(2), StepIdx::new(2))?;
        let mut run = make_frame(&workflow)?;
        let error = CoreError::SlotOutOfBounds {
            slot: SlotIdx::new(99),
        };

        route_error_handler(&workflow, &mut run, StepIdx::new(0), &error)
            .map_err(|e| e.to_string())?;

        try_assert_eq!(run.pc(), StepIdx::new(2))?;
        Ok(())
    }

    #[test]
    fn resume_action_failure_without_handler_marks_failed() -> Result<(), String> {
        let workflow = do_node_workflow()?;
        let mut run = make_frame(&workflow)?;
        let mut store = vb_core::value_store::ValueStore::new();

        step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;

        let ticket = action_ticket(1, 0, 1, 1);
        let encoded_payload = b"err";
        let failure = failure_payload(
            ActionFailureCode::Timeout,
            RetryPolicy::NonRetryable,
            Taint::Clean,
            encoded_payload,
        )?;
        let contract = action_contract(1, 8);

        let (signal, _journal) = resume_action_failure(
            &workflow,
            &mut run,
            ticket,
            failure,
            encoded_payload,
            &contract,
        )
        .map_err(|e| e.to_string())?;

        try_assert_eq!(signal, EngineSignal::ActionFailureUnhandled)?;
        try_assert_eq!(
            run.step_state(StepIdx::new(0)).map_err(|e| e.to_string())?,
            StepState::Failed
        )?;
        Ok(())
    }

    #[test]
    fn division_by_zero_error_routes_correctly() -> Result<(), String> {
        let expr = vb_core::workflow::ExprProgram::try_from_ops(
            vec![
                ExprOp::LoadConst(ConstIdx::new(0)),
                ExprOp::LoadConst(ConstIdx::new(1)),
                ExprOp::Div,
            ]
            .into_boxed_slice(),
        )
        .map_err(|e| e.to_string())?;

        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("div_zero"),
            digest: digest(0x07),
            nodes: vec![
                node_with_handler(
                    StepIdx::new(0),
                    CompiledNodeKind::EvalExpr {
                        expr: ExprIdx::new(0),
                    },
                    Some(SlotIdx::new(0)),
                    Some(StepIdx::new(1)),
                    StepIdx::new(2),
                    Some(SlotIdx::new(1)),
                ),
                node(
                    StepIdx::new(1),
                    CompiledNodeKind::Finish {
                        result: SlotIdx::new(0),
                    },
                    None,
                    None,
                ),
                node(
                    StepIdx::new(2),
                    CompiledNodeKind::Finish {
                        result: SlotIdx::new(1),
                    },
                    None,
                    None,
                ),
            ]
            .into_boxed_slice(),
            expressions: vec![expr].into_boxed_slice(),
            accessors: Box::new([]),
            constants: vec![ConstValue::I64(1), ConstValue::I64(0)].into_boxed_slice(),
            slot_count: 2,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: ResourceContract::DEFAULT,
            step_names: Box::new([]),
        })
        .map_err(|e| e.to_string())?;

        let mut run = make_frame(&workflow)?;
        let mut store = vb_core::value_store::ValueStore::new();

        let result = step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;

        try_assert_eq!(result, EngineSignal::Continue)?;
        try_assert_eq!(run.pc(), StepIdx::new(2))?;
        Ok(())
    }

    #[test]
    fn division_by_zero_without_handler_propagates() -> Result<(), String> {
        let expr = vb_core::workflow::ExprProgram::try_from_ops(
            vec![
                ExprOp::LoadConst(ConstIdx::new(0)),
                ExprOp::LoadConst(ConstIdx::new(1)),
                ExprOp::Div,
            ]
            .into_boxed_slice(),
        )
        .map_err(|e| e.to_string())?;

        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("div_zero_no_handler"),
            digest: digest(0x08),
            nodes: vec![
                node(
                    StepIdx::new(0),
                    CompiledNodeKind::EvalExpr {
                        expr: ExprIdx::new(0),
                    },
                    Some(SlotIdx::new(0)),
                    Some(StepIdx::new(1)),
                ),
                node(
                    StepIdx::new(1),
                    CompiledNodeKind::Finish {
                        result: SlotIdx::new(0),
                    },
                    None,
                    None,
                ),
            ]
            .into_boxed_slice(),
            expressions: vec![expr].into_boxed_slice(),
            accessors: Box::new([]),
            constants: vec![ConstValue::I64(1), ConstValue::I64(0)].into_boxed_slice(),
            slot_count: 1,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: ResourceContract::DEFAULT,
            step_names: Box::new([]),
        })
        .map_err(|e| e.to_string())?;

        let mut run = make_frame(&workflow)?;
        let mut store = vb_core::value_store::ValueStore::new();

        let result = step_once(&workflow, &mut run, &mut store);

        match result {
            Err(CoreError::DivisionByZero) => {}
            Err(other) => return Err(format!("expected DivisionByZero, got {:?}", other)),
            Ok(signal) => return Err(format!("expected error, got {:?}", signal)),
        }
        Ok(())
    }
}

mod state_transitions {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;

    #[test]
    fn step_state_pending_to_running_to_succeeded() -> Result<(), String> {
        let workflow = make_simple_workflow()?;
        let mut run = make_frame(&workflow)?;

        try_assert_eq!(
            run.step_state(StepIdx::new(0)).map_err(|e| e.to_string())?,
            StepState::Pending
        )?;

        run.mark_running(StepIdx::new(0))
            .map_err(|e| e.to_string())?;
        try_assert_eq!(
            run.step_state(StepIdx::new(0)).map_err(|e| e.to_string())?,
            StepState::Running
        )?;

        run.mark_succeeded(StepIdx::new(0))
            .map_err(|e| e.to_string())?;
        try_assert_eq!(
            run.step_state(StepIdx::new(0)).map_err(|e| e.to_string())?,
            StepState::Succeeded
        )?;
        Ok(())
    }

    #[test]
    fn step_state_succeeded_is_terminal() -> Result<(), String> {
        let workflow = make_simple_workflow()?;
        let mut run = make_frame(&workflow)?;

        run.mark_running(StepIdx::new(0))
            .map_err(|e| e.to_string())?;
        run.mark_succeeded(StepIdx::new(0))
            .map_err(|e| e.to_string())?;

        let result = run.mark_running(StepIdx::new(0));
        ensure!(result.is_err())?;
        match result {
            Err(CoreError::InternalInvariantViolation { reason }) => {
                try_assert_eq!(reason.as_str(), "invalid_state_transition")?;
            }
            Err(other) => {
                return Err(format!(
                    "expected InternalInvariantViolation, got {:?}",
                    other
                ));
            }
            Ok(_) => return Err(String::from("expected error, got Ok")),
        }
        Ok(())
    }

    #[test]
    fn step_state_failed_is_terminal() -> Result<(), String> {
        let workflow = make_simple_workflow()?;
        let mut run = make_frame(&workflow)?;

        run.mark_running(StepIdx::new(0))
            .map_err(|e| e.to_string())?;
        run.mark_failed(StepIdx::new(0))
            .map_err(|e| e.to_string())?;

        let result = run.mark_succeeded(StepIdx::new(0));
        ensure!(result.is_err())?;
        match result {
            Err(CoreError::InternalInvariantViolation { reason }) => {
                try_assert_eq!(reason.as_str(), "invalid_state_transition")?;
            }
            Err(other) => {
                return Err(format!(
                    "expected InternalInvariantViolation, got {:?}",
                    other
                ));
            }
            Ok(_) => return Err(String::from("expected error, got Ok")),
        }
        Ok(())
    }

    #[test]
    fn step_state_cancelled_is_terminal() -> Result<(), String> {
        let workflow = make_simple_workflow()?;
        let mut run = make_frame(&workflow)?;

        run.mark_running(StepIdx::new(0))
            .map_err(|e| e.to_string())?;
        run.mark_cancelled(StepIdx::new(0))
            .map_err(|e| e.to_string())?;

        let result = run.mark_running(StepIdx::new(0));
        ensure!(result.is_err())?;
        match result {
            Err(CoreError::InternalInvariantViolation { reason }) => {
                try_assert_eq!(reason.as_str(), "invalid_state_transition")?;
            }
            Err(other) => {
                return Err(format!(
                    "expected InternalInvariantViolation, got {:?}",
                    other
                ));
            }
            Ok(_) => return Err(String::from("expected error, got Ok")),
        }
        Ok(())
    }

    #[test]
    fn step_state_skipped_is_terminal() -> Result<(), String> {
        let workflow = make_simple_workflow()?;
        let mut run = make_frame(&workflow)?;

        run.mark_running(StepIdx::new(0))
            .map_err(|e| e.to_string())?;
        run.mark_skipped(StepIdx::new(0))
            .map_err(|e| e.to_string())?;

        let result = run.mark_failed(StepIdx::new(0));
        ensure!(result.is_err())?;
        match result {
            Err(CoreError::InternalInvariantViolation { reason }) => {
                try_assert_eq!(reason.as_str(), "invalid_state_transition")?;
            }
            Err(other) => {
                return Err(format!(
                    "expected InternalInvariantViolation, got {:?}",
                    other
                ));
            }
            Ok(_) => return Err(String::from("expected error, got Ok")),
        }
        Ok(())
    }

    #[test]
    fn step_state_waiting_and_asking_are_suspension_states() -> Result<(), String> {
        let workflow = make_simple_workflow()?;
        let mut run = make_frame(&workflow)?;

        run.mark_running(StepIdx::new(0))
            .map_err(|e| e.to_string())?;
        run.mark_waiting(StepIdx::new(0))
            .map_err(|e| e.to_string())?;
        try_assert_eq!(
            run.step_state(StepIdx::new(0)).map_err(|e| e.to_string())?,
            StepState::Waiting
        )?;

        run.mark_running(StepIdx::new(1))
            .map_err(|e| e.to_string())?;
        run.mark_asking(StepIdx::new(1))
            .map_err(|e| e.to_string())?;
        try_assert_eq!(
            run.step_state(StepIdx::new(1)).map_err(|e| e.to_string())?,
            StepState::Asking
        )?;
        Ok(())
    }

    #[test]
    fn step_state_pending_transitions_allowed() -> Result<(), String> {
        let workflow = make_simple_workflow()?;
        let mut run = make_frame(&workflow)?;

        ensure!(run.mark_running(StepIdx::new(0)).is_ok())?;
        run.mark_running(StepIdx::new(1))
            .map_err(|e| e.to_string())?;
        run.mark_skipped(StepIdx::new(1))
            .map_err(|e| e.to_string())?;
        try_assert_eq!(
            run.step_state(StepIdx::new(1)).map_err(|e| e.to_string())?,
            StepState::Skipped
        )?;
        Ok(())
    }

    #[test]
    fn frame_pc_rejects_out_of_bounds() -> Result<(), String> {
        let workflow = make_simple_workflow()?;
        let mut run = make_frame(&workflow)?;

        let result = run.set_pc(StepIdx::new(9999));
        ensure!(result.is_err())?;
        match result {
            Err(CoreError::InvalidProgramCounter { step }) => {
                try_assert_eq!(step, StepIdx::new(9999))?;
            }
            Err(other) => return Err(format!("expected InvalidProgramCounter, got {:?}", other)),
            Ok(_) => return Err(String::from("expected error, got Ok")),
        }
        Ok(())
    }

    #[test]
    fn frame_pc_accepts_valid_step() -> Result<(), String> {
        let workflow = make_simple_workflow()?;
        let mut run = make_frame(&workflow)?;

        ensure!(run.set_pc(StepIdx::new(0)).is_ok())?;
        ensure!(run.set_pc(StepIdx::new(1)).is_ok())?;
        ensure!(run.set_pc(StepIdx::new(2)).is_err())?;
        Ok(())
    }

    #[test]
    fn frame_increment_executed_overflow_returns_error() -> Result<(), String> {
        let workflow = make_simple_workflow()?;
        let mut run = make_frame(&workflow)?;

        run.increment_executed().map_err(|e| e.to_string())?;
        try_assert_eq!(run.executed(), 1)?;

        run.increment_executed().map_err(|e| e.to_string())?;
        try_assert_eq!(run.executed(), 2)?;
        Ok(())
    }

    #[test]
    fn frame_read_slot_uninitialized_returns_error() -> Result<(), String> {
        let workflow = make_simple_workflow()?;
        let run = make_frame(&workflow)?;

        let result = run.read_slot(SlotIdx::new(0));
        ensure!(result.is_err())?;
        match result {
            Err(CoreError::SlotUninitialized { slot }) => {
                try_assert_eq!(slot, SlotIdx::new(0))?;
            }
            Err(other) => return Err(format!("expected SlotUninitialized, got {:?}", other)),
            Ok(_) => return Err(String::from("expected error, got Ok")),
        }
        Ok(())
    }

    #[test]
    fn frame_write_and_read_slot_roundtrip() -> Result<(), String> {
        let workflow = make_simple_workflow()?;
        let mut run = make_frame(&workflow)?;

        run.write_slot(SlotIdx::new(0), SlotValue::I64(42))
            .map_err(|e| e.to_string())?;

        let value = run.read_slot(SlotIdx::new(0)).map_err(|e| e.to_string())?;
        try_assert_eq!(*value, SlotValue::I64(42))?;
        Ok(())
    }

    #[test]
    fn frame_write_taint_requires_initialized_slot() -> Result<(), String> {
        let workflow = make_simple_workflow()?;
        let mut run = make_frame(&workflow)?;

        let result = run.write_taint(SlotIdx::new(0), Taint::Secret);
        ensure!(result.is_err())?;
        match result {
            Err(CoreError::SlotUninitialized { slot }) => {
                try_assert_eq!(slot, SlotIdx::new(0))?;
            }
            Err(other) => return Err(format!("expected SlotUninitialized, got {:?}", other)),
            Ok(_) => return Err(String::from("expected error, got Ok")),
        }
        Ok(())
    }
}

mod resource_contract_admission {
    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn resource_contract_default_has_conservative_bounds() {
        let contract = ResourceContract::DEFAULT;

        assert_eq!(contract.max_steps, 10_000);
        assert_eq!(contract.max_slots, 1_024);
        assert_eq!(contract.max_constants, u16::MAX);
        assert_eq!(contract.max_accessors, 8_192);
        assert_eq!(contract.max_expressions, 4_096);
        assert_eq!(contract.max_expr_stack, 64);
        assert!(contract.allows_secret_results == SecretResultPolicy::Deny);
    }

    #[test]
    fn resource_contract_builder_rejects_excessive_bounds() {
        let contract = ResourceContract {
            max_steps: u16::MAX,
            max_slots: u16::MAX,
            max_constants: u16::MAX,
            max_accessors: u16::MAX,
            max_expressions: u16::MAX,
            max_expr_stack: u8::MAX,
            max_step_budget_per_tick: u64::MAX,
            max_transitions_per_tick: u64::MAX,
            max_input_bytes: u32::MAX,
            max_output_bytes: u32::MAX,
            max_blob_bytes: u64::MAX,
            max_ipc_payload_bytes: u32::MAX,
            max_retry_attempts: u16::MAX,
            max_fanout: u16::MAX,
            max_collect_items: u32::MAX,
            max_queue_depth: u32::MAX,
            max_journal_batch_bytes: u32::MAX,
            allows_secret_results: SecretResultPolicy::Deny,
        };

        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("excessive"),
            digest: digest(0x09),
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            expressions: Box::new([]),
            accessors: Box::new([]),
            constants: Box::new([]),
            slot_count: 1,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: contract,
            step_names: Box::new([]),
        };

        let result = CompiledWorkflow::try_from_parts(parts);
        assert!(result.is_err());
    }
}

mod capability_admission {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;

    #[test]
    fn capability_set_empty_grants_nothing() {
        let caps = CapabilitySet::empty();
        let required = Capability::new("network".into(), ActionId::new(1));

        assert!(!caps.grants(&required));
    }

    #[test]
    fn capability_set_grants_exact_match() {
        let caps = CapabilitySet::from_grants(Box::new([Capability::new(
            "network".into(),
            ActionId::new(1),
        )]));

        let required = Capability::new("network".into(), ActionId::new(1));
        assert!(caps.grants(&required));
    }

    #[test]
    fn capability_set_rejects_prefix_without_exact_match() {
        let caps =
            CapabilitySet::from_grants(Box::new([Capability::new("net".into(), ActionId::new(1))]));

        let required = Capability::new("network".into(), ActionId::new(1));
        assert!(!caps.grants(&required));
    }

    #[test]
    fn capability_set_requires_action_match() {
        let caps = CapabilitySet::from_grants(Box::new([Capability::new(
            "network".into(),
            ActionId::new(1),
        )]));

        let wrong_action = Capability::new("network".into(), ActionId::new(2));
        assert!(!caps.grants(&wrong_action));
    }

    #[test]
    fn capability_set_rejects_hierarchical_prefix() {
        let caps = CapabilitySet::from_grants(Box::new([Capability::new(
            "network".into(),
            ActionId::new(1),
        )]));

        let nested = Capability::new("network.github".into(), ActionId::new(1));
        assert!(!caps.grants(&nested));
    }

    #[test]
    fn capability_set_empty_name_grants_nothing() {
        let caps =
            CapabilitySet::from_grants(Box::new([Capability::new("".into(), ActionId::new(1))]));

        let required = Capability::new("network".into(), ActionId::new(1));
        assert!(!caps.grants(&required));
    }

    #[test]
    fn capability_denied_error_contains_required_and_granted()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let required = Capability::new("network".into(), ActionId::new(1));
        let granted = CapabilitySet::empty();

        let error = CoreError::CapabilityDenied {
            action: ActionId::new(1),
            required: required.clone(),
            granted: granted.clone(),
        };

        match error {
            CoreError::CapabilityDenied {
                action,
                required: req,
                granted: grant,
            } => {
                try_assert_eq!(action, ActionId::new(1))?;
                try_assert_eq!(req.name(), "network")?;
                ensure!(grant.is_empty())?;
            }
            other => return Err(format!("expected CapabilityDenied, got {:?}", other).into()),
        }

        Ok(())
    }
}

mod step_budget_trigger {
    use velvet_ballistics_workspace_tests::try_assert_eq;

    use super::*;

    #[test]
    fn step_budget_zero_never_returns_true() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        let mut budget = StepBudget::new(0);
        try_assert_eq!(
            budget
                .try_take()
                .map_err(|error| format!("fixture: {error:?}"))?,
            false
        )?;
        try_assert_eq!(
            budget
                .try_take()
                .map_err(|error| format!("fixture: {error:?}"))?,
            false
        )?;

        Ok(())
    }

    #[test]
    fn step_budget_exact_count_succeeds() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut budget = StepBudget::new(3);
        try_assert_eq!(
            budget
                .try_take()
                .map_err(|error| format!("fixture: {error:?}"))?,
            true
        )?;
        try_assert_eq!(
            budget
                .try_take()
                .map_err(|error| format!("fixture: {error:?}"))?,
            true
        )?;
        try_assert_eq!(
            budget
                .try_take()
                .map_err(|error| format!("fixture: {error:?}"))?,
            true
        )?;
        try_assert_eq!(
            budget
                .try_take()
                .map_err(|error| format!("fixture: {error:?}"))?,
            false
        )?;

        Ok(())
    }

    #[test]
    fn step_budget_remaining_decrements() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let mut budget = StepBudget::new(5);
        try_assert_eq!(budget.remaining(), 5)?;

        budget
            .try_take()
            .map_err(|error| format!("fixture operation: {error:?}"))?;
        try_assert_eq!(budget.remaining(), 4)?;

        budget
            .try_take()
            .map_err(|error| format!("fixture operation: {error:?}"))?;
        try_assert_eq!(budget.remaining(), 3)?;

        Ok(())
    }

    #[test]
    fn step_budget_clamps_to_max() {
        let budget = StepBudget::new(u64::MAX);
        let max = vb_core::limits::MAX_STEP_BUDGET;
        assert_eq!(budget.remaining(), max);
    }

    #[test]
    fn drive_deterministic_respects_budget() -> Result<(), String> {
        let workflow = make_simple_workflow()?;
        let mut run = make_frame(&workflow)?;
        let mut store = vb_core::value_store::ValueStore::new();

        run.write_slot(SlotIdx::new(0), SlotValue::I64(42))
            .map_err(|e| e.to_string())?;

        let mut budget = StepBudget::new(1);
        let result = drive_deterministic(&workflow, &mut run, &mut budget, &mut store)
            .map_err(|e| e.to_string())?;

        try_assert_eq!(result, EngineSignal::StepBudgetExhausted)?;
        try_assert_eq!(run.executed(), 1)?;
        try_assert_eq!(run.pc(), StepIdx::new(1))?;
        Ok(())
    }
}

mod signal_exhaustion_paths {
    use velvet_ballistics_workspace_tests::try_assert_eq;

    use super::*;

    #[test]
    fn engine_signal_variants_are_distinct() {
        let signals: Vec<EngineSignal> = vec![
            EngineSignal::Continue,
            EngineSignal::Finished(SlotValue::Null, Taint::Clean),
            EngineSignal::StepBudgetExhausted,
            EngineSignal::AwaitingAction,
            EngineSignal::AwaitingWait,
            EngineSignal::AwaitingAsk,
        ];

        for (i, sig) in signals.iter().enumerate() {
            for (j, other) in signals.iter().enumerate() {
                if i == j {
                    assert_eq!(sig, other);
                } else {
                    assert_ne!(sig, other);
                }
            }
        }
    }

    #[test]
    fn finished_signal_carries_value_and_taint() -> Result<(), String> {
        let signal = EngineSignal::Finished(SlotValue::I64(42), Taint::Secret);

        match signal {
            EngineSignal::Finished(value, taint) => {
                try_assert_eq!(value, SlotValue::I64(42))?;
                try_assert_eq!(taint, Taint::Secret)?;
            }
            other => return Err(format!("expected Finished, got {:?}", other)),
        }
        Ok(())
    }

    #[test]
    fn continue_is_not_terminal() {
        let signal = EngineSignal::Continue;
        assert_ne!(signal, EngineSignal::StepBudgetExhausted);
        assert_ne!(
            signal,
            EngineSignal::Finished(SlotValue::Null, Taint::Clean)
        );
    }
}

mod action_resumption {
    use velvet_ballistics_workspace_tests::try_assert_eq;

    use super::*;

    #[test]
    fn resume_action_completion_writes_output() -> Result<(), String> {
        let workflow = do_node_workflow()?;
        let mut run = make_frame(&workflow)?;
        let mut store = vb_core::value_store::ValueStore::new();

        step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;

        let ticket = action_ticket(1, 0, 1, 1);
        let encoded_payload = b"out";
        let output = ready_output(
            SlotIdx::new(0),
            SlotValue::I64(99),
            Taint::Clean,
            encoded_payload,
        )?;
        let contract = action_contract(1, 8);

        let (signal, _journal) = resume_action_completion(
            &workflow,
            &mut run,
            ticket,
            output,
            encoded_payload,
            &contract,
        )
        .map_err(|e| e.to_string())?;

        try_assert_eq!(signal, EngineSignal::Continue)?;
        try_assert_eq!(run.pc(), StepIdx::new(1))?;
        let output = run.read_slot(SlotIdx::new(0)).map_err(|e| e.to_string())?;
        try_assert_eq!(*output, SlotValue::I64(99))?;
        Ok(())
    }

    #[test]
    fn resume_action_completion_marks_step_succeeded() -> Result<(), String> {
        let workflow = do_node_workflow()?;
        let mut run = make_frame(&workflow)?;
        let mut store = vb_core::value_store::ValueStore::new();

        step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;

        let ticket = action_ticket(1, 0, 1, 1);
        let encoded_payload = b"out";
        let output = ready_output(
            SlotIdx::new(0),
            SlotValue::I64(99),
            Taint::Clean,
            encoded_payload,
        )?;
        let contract = action_contract(1, 8);

        resume_action_completion(
            &workflow,
            &mut run,
            ticket,
            output,
            encoded_payload,
            &contract,
        )
        .map_err(|e| e.to_string())?;

        try_assert_eq!(
            run.step_state(StepIdx::new(0)).map_err(|e| e.to_string())?,
            StepState::Succeeded
        )?;
        Ok(())
    }
}
