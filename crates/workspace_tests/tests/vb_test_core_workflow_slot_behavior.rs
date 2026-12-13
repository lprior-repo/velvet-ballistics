use vb_core::workflow::node;
use vb_core::{
    CoreError, EngineSignal, RunFrame, StepBudget, StepState, ValueStore, drive_deterministic,
    ids::{ConstIdx, RunId, SlotIdx, StepIdx, WorkflowDigest},
    new_run_frame, run_until_blocked, step_once, validate_compiled_workflow,
    value::{ConstValue, SlotValue, Taint},
    workflow::{CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts},
};

fn two_step_workflow(value: i64) -> CompiledWorkflow {
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("test_two_step"),
        digest: WorkflowDigest::from_bytes([0xAB; 32]),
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
        constants: vec![ConstValue::I64(value)].into_boxed_slice(),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
    .expect("workflow construction should succeed for valid parts")
}

fn three_step_workflow() -> CompiledWorkflow {
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("test_three_step"),
        digest: WorkflowDigest::from_bytes([0xCD; 32]),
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
                CompiledNodeKind::Copy {
                    source: SlotIdx::new(0),
                },
                Some(SlotIdx::new(1)),
                Some(StepIdx::new(2)),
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
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: vec![ConstValue::I64(42)].into_boxed_slice(),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
    .expect("workflow construction should succeed for valid parts")
}

fn suspend_on_action_workflow() -> CompiledWorkflow {
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([vb_core::workflow::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::workflow::InputSlotKind::Any,
            constraint: vb_core::workflow::CompiledInputConstraint::required(),
        }]),
        name: Box::<str>::from("test_do_suspend"),
        digest: WorkflowDigest::from_bytes([0xDD; 32]),
        nodes: vec![node(
            StepIdx::new(0),
            CompiledNodeKind::Do {
                action: vb_core::ids::ActionId::new(1),
                input: SlotIdx::new(0),
            },
            Some(SlotIdx::new(0)),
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
    .expect("workflow construction should succeed for valid parts")
}

fn make_frame(workflow: &CompiledWorkflow, run_id: u64) -> RunFrame {
    new_run_frame(RunId::new(run_id), workflow).expect("frame creation should succeed")
}

mod behavior_new_run_frame {
    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn given_valid_workflow_when_new_run_frame_then_returns_valid_frame() {
        let workflow = two_step_workflow(100);

        let frame = new_run_frame(RunId::new(1), &workflow);

        let frame = frame.expect("frame should be created");
        assert_eq!(frame.run_id(), RunId::new(1));
        assert_eq!(frame.pc(), workflow.entry());
        assert_eq!(frame.step_count(), 2);
        assert_eq!(frame.slot_count(), 1);
        assert_eq!(frame.executed(), 0);
    }

    #[test]
    fn given_workflow_with_zero_slots_when_new_run_frame_then_returns_valid_frame() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("zero_slots"),
            digest: WorkflowDigest::from_bytes([0xEE; 32]),
            nodes: vec![
                node(
                    StepIdx::new(0),
                    CompiledNodeKind::Nop,
                    None,
                    Some(StepIdx::new(1)),
                ),
                node(StepIdx::new(1), CompiledNodeKind::Nop, None, None),
            ]
            .into_boxed_slice(),
            expressions: Box::new([]),
            accessors: Box::new([]),
            constants: Box::new([]),
            slot_count: 0,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: ResourceContract::DEFAULT,
            step_names: Box::new([]),
        })
        .expect("workflow should be valid");

        let result = new_run_frame(RunId::new(1), &workflow);

        assert!(
            result.is_ok(),
            "frame with 0 slots should be created successfully"
        );
        assert_eq!(result.unwrap().slot_count(), 0);
    }
}

mod behavior_run_until_blocked {
    use super::*;

    #[test]
    fn given_two_step_workflow_when_run_until_blocked_then_finishes_with_result() {
        let workflow = two_step_workflow(42);
        let mut frame = make_frame(&workflow, 1);
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut frame, StepBudget::MAX, &mut store);

        let signal = result.expect("run_until_blocked should not error");
        assert_eq!(
            signal,
            EngineSignal::Finished(SlotValue::I64(42), Taint::Clean)
        );
        assert_eq!(frame.executed(), 2);
    }

    #[test]
    fn given_three_step_workflow_when_run_until_blocked_then_finishes_correctly() {
        let workflow = three_step_workflow();
        let mut frame = make_frame(&workflow, 2);
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut frame, StepBudget::MAX, &mut store);

        let signal = result.expect("run_until_blocked should not error");
        assert_eq!(
            signal,
            EngineSignal::Finished(SlotValue::I64(42), Taint::Clean)
        );
        assert_eq!(frame.executed(), 3);
    }

    #[test]
    fn given_workflow_with_zero_budget_when_run_until_blocked_then_returns_exhausted() {
        let workflow = two_step_workflow(42);
        let mut frame = make_frame(&workflow, 3);
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut frame, StepBudget::new(0), &mut store);

        let signal = result.expect("run_until_blocked should not error");
        assert_eq!(signal, EngineSignal::StepBudgetExhausted);
        assert_eq!(frame.executed(), 0);
    }

    #[test]
    fn given_workflow_with_limited_budget_when_run_until_blocked_then_stops_at_budget() {
        let workflow = three_step_workflow();
        let mut frame = make_frame(&workflow, 4);
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut frame, StepBudget::new(2), &mut store);

        let signal = result.expect("run_until_blocked should not error");
        assert_eq!(signal, EngineSignal::StepBudgetExhausted);
        assert_eq!(frame.executed(), 2);
        assert_eq!(frame.pc(), StepIdx::new(2));
    }

    #[test]
    fn given_workflow_with_exact_budget_when_run_until_blocked_then_finishes() {
        let workflow = two_step_workflow(99);
        let mut frame = make_frame(&workflow, 5);
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut frame, StepBudget::new(2), &mut store);

        let signal = result.expect("run_until_blocked should not error");
        assert_eq!(
            signal,
            EngineSignal::Finished(SlotValue::I64(99), Taint::Clean)
        );
    }

    #[test]
    fn given_do_suspend_workflow_when_run_until_blocked_then_returns_awaiting_action() {
        let workflow = suspend_on_action_workflow();
        let mut frame = make_frame(&workflow, 6);
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut frame, StepBudget::MAX, &mut store);

        let signal = result.expect("run_until_blocked should not error");
        assert_eq!(signal, EngineSignal::AwaitingAction);
        assert_eq!(frame.executed(), 0);
    }
}

mod behavior_drive_deterministic {
    use super::*;

    #[test]
    fn given_workflow_when_drive_deterministic_then_consumes_budget() {
        let workflow = two_step_workflow(77);
        let mut frame = make_frame(&workflow, 7);
        let mut store = ValueStore::new();
        let mut budget = StepBudget::new(1);

        let result = drive_deterministic(&workflow, &mut frame, &mut budget, &mut store);

        let signal = result.expect("drive_deterministic should not error");
        assert_eq!(signal, EngineSignal::StepBudgetExhausted);
        assert_eq!(frame.executed(), 1);
        assert_eq!(budget.remaining(), 0);
    }

    #[test]
    fn given_workflow_when_drive_deterministic_continues_while_budget_remains() {
        let workflow = two_step_workflow(77);
        let mut frame = make_frame(&workflow, 8);
        let mut store = ValueStore::new();
        let mut budget = StepBudget::new(10);

        let result = drive_deterministic(&workflow, &mut frame, &mut budget, &mut store);

        let signal = result.expect("drive_deterministic should not error");
        assert_eq!(
            signal,
            EngineSignal::Finished(SlotValue::I64(77), Taint::Clean)
        );
        assert_eq!(budget.remaining(), 8);
    }
}

mod behavior_step_once {
    use super::*;

    #[test]
    fn given_two_step_workflow_when_step_once_then_executes_first_step() {
        let workflow = two_step_workflow(55);
        let mut frame = make_frame(&workflow, 9);
        let mut store = ValueStore::new();

        let result = step_once(&workflow, &mut frame, &mut store);

        let signal = result.expect("step_once should not error");
        assert_eq!(signal, EngineSignal::Continue);
        assert_eq!(frame.pc(), StepIdx::new(1));
        assert_eq!(frame.executed(), 1);
    }

    #[test]
    fn given_finish_step_when_step_once_then_returns_finished() {
        let workflow = two_step_workflow(55);
        let mut frame = make_frame(&workflow, 10);
        frame
            .write_slot(SlotIdx::new(0), SlotValue::I64(55))
            .expect("slot write should succeed");
        frame
            .set_pc(StepIdx::new(1))
            .expect("set_pc should succeed");
        let mut store = ValueStore::new();

        let result = step_once(&workflow, &mut frame, &mut store);

        let signal = result.expect("step_once should not error");
        assert_eq!(
            signal,
            EngineSignal::Finished(SlotValue::I64(55), Taint::Clean)
        );
    }

    #[test]
    fn given_do_node_when_step_once_then_returns_awaiting_action() {
        let workflow = suspend_on_action_workflow();
        let mut frame = make_frame(&workflow, 11);
        let mut store = ValueStore::new();

        let result = step_once(&workflow, &mut frame, &mut store);

        let signal = result.expect("step_once should not error");
        assert_eq!(signal, EngineSignal::AwaitingAction);
    }
}

mod behavior_slot_management {
    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn given_empty_frame_when_write_and_read_slot_then_roundtrips_correctly() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("slot_test"),
            digest: WorkflowDigest::from_bytes([0xFF; 32]),
            nodes: vec![node(StepIdx::new(0), CompiledNodeKind::Nop, None, None)]
                .into_boxed_slice(),
            expressions: Box::new([]),
            accessors: Box::new([]),
            constants: Box::new([]),
            slot_count: 2,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: ResourceContract::DEFAULT,
            step_names: Box::new([]),
        })
        .unwrap();
        let mut frame = make_frame(&workflow, 20);

        frame
            .write_slot(SlotIdx::new(0), SlotValue::I64(100))
            .expect("write should succeed");
        frame
            .write_slot(SlotIdx::new(1), SlotValue::Bool(true))
            .expect("write should succeed");

        assert_eq!(
            frame
                .read_slot(SlotIdx::new(0))
                .expect("read should succeed"),
            &SlotValue::I64(100)
        );
        assert_eq!(
            frame
                .read_slot(SlotIdx::new(1))
                .expect("read should succeed"),
            &SlotValue::Bool(true)
        );
    }

    #[test]
    fn given_frame_when_read_uninitialized_slot_then_returns_error() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("slot_test"),
            digest: WorkflowDigest::from_bytes([0x11; 32]),
            nodes: vec![node(StepIdx::new(0), CompiledNodeKind::Nop, None, None)]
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
        .unwrap();
        let frame = make_frame(&workflow, 21);

        let result = frame.read_slot(SlotIdx::new(0));

        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, CoreError::SlotUninitialized { slot } if slot == SlotIdx::new(0)));
    }

    #[test]
    fn given_frame_when_read_out_of_bounds_slot_then_returns_error() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("slot_test"),
            digest: WorkflowDigest::from_bytes([0x22; 32]),
            nodes: vec![node(StepIdx::new(0), CompiledNodeKind::Nop, None, None)]
                .into_boxed_slice(),
            expressions: Box::new([]),
            accessors: Box::new([]),
            constants: Box::new([]),
            slot_count: 2,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: ResourceContract::DEFAULT,
            step_names: Box::new([]),
        })
        .unwrap();
        let frame = make_frame(&workflow, 22);

        let result = frame.read_slot(SlotIdx::new(99));

        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, CoreError::SlotOutOfBounds { slot } if slot == SlotIdx::new(99)));
    }

    #[test]
    fn given_frame_when_write_and_read_taint_then_roundtrips() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("taint_test"),
            digest: WorkflowDigest::from_bytes([0x33; 32]),
            nodes: vec![node(StepIdx::new(0), CompiledNodeKind::Nop, None, None)]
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
        .unwrap();
        let mut frame = make_frame(&workflow, 23);

        frame
            .write_slot(SlotIdx::new(0), SlotValue::Null)
            .expect("write should succeed");

        frame
            .write_taint(SlotIdx::new(0), Taint::Secret)
            .expect("taint write should succeed");

        let taint = frame
            .read_taint(SlotIdx::new(0))
            .expect("taint read should succeed");
        assert_eq!(taint, Taint::Secret);
    }

    #[test]
    fn given_frame_when_write_taint_to_uninitialized_slot_then_returns_error() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("taint_test"),
            digest: WorkflowDigest::from_bytes([0x44; 32]),
            nodes: vec![node(StepIdx::new(0), CompiledNodeKind::Nop, None, None)]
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
        .unwrap();
        let mut frame = make_frame(&workflow, 24);

        let result = frame.write_taint(SlotIdx::new(0), Taint::Secret);

        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, CoreError::SlotUninitialized { slot } if slot == SlotIdx::new(0)));
    }

    #[test]
    fn given_frame_when_overwrite_slot_then_new_value_replaces_old() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("overwrite_test"),
            digest: WorkflowDigest::from_bytes([0x55; 32]),
            nodes: vec![node(StepIdx::new(0), CompiledNodeKind::Nop, None, None)]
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
        .unwrap();
        let mut frame = make_frame(&workflow, 25);

        frame
            .write_slot(SlotIdx::new(0), SlotValue::I64(10))
            .expect("initial write should succeed");

        frame
            .write_slot(SlotIdx::new(0), SlotValue::Bool(false))
            .expect("overwrite should succeed");

        assert_eq!(
            frame
                .read_slot(SlotIdx::new(0))
                .expect("read should succeed"),
            &SlotValue::Bool(false)
        );
    }
}

mod behavior_step_state_transitions {
    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn given_frame_when_mark_steps_through_state_machine_then_states_correct() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("state_test"),
            digest: WorkflowDigest::from_bytes([0x66; 32]),
            nodes: vec![
                node(
                    StepIdx::new(0),
                    CompiledNodeKind::Nop,
                    None,
                    Some(StepIdx::new(1)),
                ),
                node(
                    StepIdx::new(1),
                    CompiledNodeKind::Nop,
                    None,
                    Some(StepIdx::new(2)),
                ),
                node(StepIdx::new(2), CompiledNodeKind::Nop, None, None),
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
        .unwrap();
        let mut frame = make_frame(&workflow, 30);

        assert_eq!(
            frame
                .step_state(StepIdx::new(0))
                .expect("step_state should succeed"),
            StepState::Pending
        );
        assert_eq!(
            frame
                .step_state(StepIdx::new(1))
                .expect("step_state should succeed"),
            StepState::Pending
        );
        assert_eq!(
            frame
                .step_state(StepIdx::new(2))
                .expect("step_state should succeed"),
            StepState::Pending
        );

        frame
            .mark_running(StepIdx::new(0))
            .expect("mark_running should succeed");
        frame
            .mark_succeeded(StepIdx::new(0))
            .expect("mark_succeeded should succeed");

        assert_eq!(
            frame
                .step_state(StepIdx::new(0))
                .expect("step_state should succeed"),
            StepState::Succeeded
        );

        frame
            .mark_running(StepIdx::new(1))
            .expect("mark_running should succeed");
        frame
            .mark_failed(StepIdx::new(1))
            .expect("mark_failed should succeed");

        assert_eq!(
            frame
                .step_state(StepIdx::new(1))
                .expect("step_state should succeed"),
            StepState::Failed
        );
    }

    #[test]
    fn given_frame_when_mark_step_out_of_bounds_then_returns_error() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("state_test"),
            digest: WorkflowDigest::from_bytes([0x77; 32]),
            nodes: vec![node(StepIdx::new(0), CompiledNodeKind::Nop, None, None)]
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
        .unwrap();
        let mut frame = make_frame(&workflow, 31);

        let result = frame.mark_running(StepIdx::new(99));

        assert!(result.is_err());
    }

    #[test]
    fn given_frame_when_mark_terminal_state_then_transition_blocked() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("state_test"),
            digest: WorkflowDigest::from_bytes([0x88; 32]),
            nodes: vec![node(StepIdx::new(0), CompiledNodeKind::Nop, None, None)]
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
        .unwrap();
        let mut frame = make_frame(&workflow, 32);

        frame
            .mark_running(StepIdx::new(0))
            .expect("mark_running should succeed");
        frame
            .mark_succeeded(StepIdx::new(0))
            .expect("mark_succeeded should succeed");

        let result = frame.mark_running(StepIdx::new(0));

        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(
            matches!(err, CoreError::InternalInvariantViolation { reason } if reason.as_str() == "invalid_state_transition")
        );
    }
}

mod behavior_run_frame_reinitialize {
    use super::*;

    #[test]
    fn given_used_frame_when_reinitialize_then_resets_state() {
        let workflow = two_step_workflow(42);
        let mut frame = make_frame(&workflow, 40);

        let mut store = ValueStore::new();
        run_until_blocked(&workflow, &mut frame, StepBudget::MAX, &mut store)
            .expect("run should succeed");

        assert_eq!(frame.executed(), 2);

        let result = frame.reinitialize(RunId::new(99), StepIdx::new(0), 2, 1);

        result.expect("reinitialize should succeed");
        assert_eq!(frame.run_id(), RunId::new(99));
        assert_eq!(frame.pc(), StepIdx::new(0));
        assert_eq!(frame.executed(), 0);
        assert_eq!(
            frame
                .step_state(StepIdx::new(0))
                .expect("step_state should succeed"),
            StepState::Pending
        );
        assert_eq!(
            frame
                .step_state(StepIdx::new(1))
                .expect("step_state should succeed"),
            StepState::Pending
        );
    }

    #[test]
    fn given_frame_when_reinitialize_with_different_dimensions_then_returns_error() {
        let workflow = two_step_workflow(42);
        let mut frame = make_frame(&workflow, 41);

        let result = frame.reinitialize(RunId::new(99), StepIdx::new(0), 3, 1);

        assert!(result.is_err());
    }

    #[test]
    fn given_frame_when_reinitialize_with_out_of_bounds_entry_then_returns_error() {
        let workflow = two_step_workflow(42);
        let mut frame = make_frame(&workflow, 42);

        let result = frame.reinitialize(RunId::new(99), StepIdx::new(99), 2, 1);

        assert!(result.is_err());
    }
}

mod behavior_engine_signals {
    use super::*;

    #[test]
    fn given_workflow_when_execute_to_finish_then_signal_carries_correct_taint() {
        let workflow = two_step_workflow(42);
        let mut frame = make_frame(&workflow, 50);
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut frame, StepBudget::MAX, &mut store);

        let signal = result.expect("run_until_blocked should succeed");
        match signal {
            EngineSignal::Finished(value, taint) => {
                assert_eq!(value, SlotValue::I64(42));
                assert_eq!(taint, Taint::Clean);
            }
            _ => panic!("Expected Finished signal, got {:?}", signal),
        }
    }

    #[test]
    fn given_do_workflow_when_step_once_then_awaiting_action_signal() {
        let workflow = suspend_on_action_workflow();
        let mut frame = make_frame(&workflow, 51);
        let mut store = ValueStore::new();

        let result = step_once(&workflow, &mut frame, &mut store);

        let signal = result.expect("step_once should succeed");
        assert_eq!(signal, EngineSignal::AwaitingAction);
    }

    #[test]
    fn given_workflow_when_budget_exhausted_then_step_budget_exhausted_signal() {
        let workflow = three_step_workflow();
        let mut frame = make_frame(&workflow, 52);
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut frame, StepBudget::new(0), &mut store);

        let signal = result.expect("run_until_blocked should succeed");
        assert_eq!(signal, EngineSignal::StepBudgetExhausted);
    }
}

mod behavior_error_propagation {
    use super::*;

    #[test]
    fn given_workflow_with_empty_nodes_when_validated_then_returns_error() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("empty_nodes"),
            digest: WorkflowDigest::from_bytes([0x33; 32]),
            nodes: vec![].into_boxed_slice(),
            expressions: Box::new([]),
            accessors: Box::new([]),
            constants: Box::new([]),
            slot_count: 0,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: ResourceContract::DEFAULT,
            step_names: Box::new([]),
        };

        let result = validate_compiled_workflow(&parts);

        assert!(result.is_err());
    }
}

mod behavior_parallel_in_flight {
    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn given_frame_when_add_sub_parallel_in_flight_then_counts_correct() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("parallel_test"),
            digest: WorkflowDigest::from_bytes([0x99; 32]),
            nodes: vec![node(StepIdx::new(0), CompiledNodeKind::Nop, None, None)]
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
        .unwrap();
        let mut frame = make_frame(&workflow, 70);

        assert_eq!(frame.parallel_in_flight(), 0);

        frame.add_parallel_in_flight(5).expect("add should succeed");

        assert_eq!(frame.parallel_in_flight(), 5);

        frame.sub_parallel_in_flight(3).expect("sub should succeed");

        assert_eq!(frame.parallel_in_flight(), 2);
    }

    #[test]
    fn given_frame_when_parallel_in_flight_underflows_then_returns_error() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("parallel_test"),
            digest: WorkflowDigest::from_bytes([0xAA; 32]),
            nodes: vec![node(StepIdx::new(0), CompiledNodeKind::Nop, None, None)]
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
        .unwrap();
        let mut frame = make_frame(&workflow, 71);

        let result = frame.sub_parallel_in_flight(1);

        assert!(result.is_err());
    }
}

mod behavior_slot_snapshots {
    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn given_frame_with_written_slots_when_slots_snapshot_then_contains_all_values() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("snapshot_test"),
            digest: WorkflowDigest::from_bytes([0xBB; 32]),
            nodes: vec![node(StepIdx::new(0), CompiledNodeKind::Nop, None, None)]
                .into_boxed_slice(),
            expressions: Box::new([]),
            accessors: Box::new([]),
            constants: Box::new([]),
            slot_count: 3,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: ResourceContract::DEFAULT,
            step_names: Box::new([]),
        })
        .unwrap();
        let mut frame = make_frame(&workflow, 80);

        frame
            .write_slot(SlotIdx::new(0), SlotValue::I64(1))
            .expect("write should succeed");
        frame
            .write_slot(SlotIdx::new(2), SlotValue::Bool(true))
            .expect("write should succeed");

        let snapshot = frame.slots_snapshot();

        assert_eq!(snapshot.len(), 3);
        assert_eq!(snapshot[0], Some(SlotValue::I64(1)));
        assert_eq!(snapshot[1], None);
        assert_eq!(snapshot[2], Some(SlotValue::Bool(true)));
    }

    #[test]
    fn given_frame_when_initialized_slots_then_returns_only_written() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("snapshot_test"),
            digest: WorkflowDigest::from_bytes([0xCC; 32]),
            nodes: vec![node(StepIdx::new(0), CompiledNodeKind::Nop, None, None)]
                .into_boxed_slice(),
            expressions: Box::new([]),
            accessors: Box::new([]),
            constants: Box::new([]),
            slot_count: 3,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: ResourceContract::DEFAULT,
            step_names: Box::new([]),
        })
        .unwrap();
        let mut frame = make_frame(&workflow, 81);

        frame
            .write_slot(
                SlotIdx::new(1),
                SlotValue::Symbol(vb_core::ids::SymbolId::new(5)),
            )
            .expect("write should succeed");

        let initialized = frame
            .initialized_slots()
            .expect("initialized_slots should succeed");

        assert_eq!(initialized.len(), 1);
        assert_eq!(initialized[0].0, SlotIdx::new(1));
        assert_eq!(
            initialized[0].1,
            SlotValue::Symbol(vb_core::ids::SymbolId::new(5))
        );
        assert_eq!(initialized[0].2, Taint::Clean);
    }
}

mod behavior_validate_compiled_workflow {
    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn given_valid_workflow_parts_when_validate_then_returns_ok() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("validate_test"),
            digest: WorkflowDigest::from_bytes([0x12; 32]),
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
        };

        let result = validate_compiled_workflow(&parts);

        assert!(result.is_ok());
    }

    #[test]
    fn given_workflow_with_empty_nodes_when_validate_then_returns_error() {
        let result = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("empty"),
            digest: WorkflowDigest::from_bytes([0xDD; 32]),
            nodes: vec![].into_boxed_slice(),
            expressions: Box::new([]),
            accessors: Box::new([]),
            constants: Box::new([]),
            slot_count: 0,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: ResourceContract::DEFAULT,
            step_names: Box::new([]),
        });

        assert!(result.is_err());
    }
}

mod behavior_taint_propagation {
    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn given_frame_when_write_slot_with_taint_then_both_set() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("taint_test"),
            digest: WorkflowDigest::from_bytes([0xEE; 32]),
            nodes: vec![node(StepIdx::new(0), CompiledNodeKind::Nop, None, None)]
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
        .unwrap();
        let mut frame = make_frame(&workflow, 90);

        frame
            .write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(99), Taint::Secret)
            .expect("write with taint should succeed");

        assert_eq!(
            frame
                .read_slot(SlotIdx::new(0))
                .expect("read should succeed"),
            &SlotValue::I64(99)
        );
        assert_eq!(
            frame
                .read_taint(SlotIdx::new(0))
                .expect("taint read should succeed"),
            Taint::Secret
        );
    }

    #[test]
    fn given_frame_when_write_taint_out_of_bounds_then_returns_error() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("taint_test"),
            digest: WorkflowDigest::from_bytes([0xFF; 32]),
            nodes: vec![node(StepIdx::new(0), CompiledNodeKind::Nop, None, None)]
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
        .unwrap();
        let mut frame = make_frame(&workflow, 91);

        let result = frame.write_taint(SlotIdx::new(99), Taint::Secret);

        assert!(result.is_err());
    }
}

mod behavior_pc_manipulation {
    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn given_frame_when_set_pc_valid_then_pc_updated() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("pc_test"),
            digest: WorkflowDigest::from_bytes([0x11; 32]),
            nodes: vec![
                node(
                    StepIdx::new(0),
                    CompiledNodeKind::Nop,
                    None,
                    Some(StepIdx::new(1)),
                ),
                node(
                    StepIdx::new(1),
                    CompiledNodeKind::Nop,
                    None,
                    Some(StepIdx::new(2)),
                ),
                node(
                    StepIdx::new(2),
                    CompiledNodeKind::Nop,
                    None,
                    Some(StepIdx::new(3)),
                ),
                node(
                    StepIdx::new(3),
                    CompiledNodeKind::Nop,
                    None,
                    Some(StepIdx::new(4)),
                ),
                node(StepIdx::new(4), CompiledNodeKind::Nop, None, None),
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
        .unwrap();
        let mut frame = make_frame(&workflow, 100);

        let result = frame.set_pc(StepIdx::new(3));

        assert!(result.is_ok());
        assert_eq!(frame.pc(), StepIdx::new(3));
    }

    #[test]
    fn given_frame_when_set_pc_out_of_bounds_then_pc_unchanged() {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("pc_test"),
            digest: WorkflowDigest::from_bytes([0x22; 32]),
            nodes: vec![
                node(
                    StepIdx::new(0),
                    CompiledNodeKind::Nop,
                    None,
                    Some(StepIdx::new(1)),
                ),
                node(
                    StepIdx::new(1),
                    CompiledNodeKind::Nop,
                    None,
                    Some(StepIdx::new(2)),
                ),
                node(StepIdx::new(2), CompiledNodeKind::Nop, None, None),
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
        .unwrap();
        let mut frame = make_frame(&workflow, 101);
        let original_pc = frame.pc();

        let result = frame.set_pc(StepIdx::new(99));

        assert!(result.is_err());
        assert_eq!(frame.pc(), original_pc);
    }
}
