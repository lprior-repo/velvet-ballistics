use vb_core::workflow::node;
use vb_core::{
    CoreError, EngineSignal, RunFrame, StepBudget, StepState, ValueStore, drive_deterministic,
    ids::{ConstIdx, RunId, SlotIdx, StepIdx, WorkflowDigest},
    new_run_frame, run_until_blocked, step_once, validate_compiled_workflow,
    value::{ConstValue, SlotValue, Taint},
    workflow::{CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts},
};

fn two_step_workflow(
    value: i64,
) -> std::result::Result<CompiledWorkflow, Box<dyn std::error::Error>> {
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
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
    .map_err(|error| format!("workflow construction should succeed for valid parts: {error:?}"))?)
}

fn three_step_workflow() -> std::result::Result<CompiledWorkflow, Box<dyn std::error::Error>> {
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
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
    .map_err(|error| format!("workflow construction should succeed for valid parts: {error:?}"))?)
}

fn suspend_on_action_workflow() -> std::result::Result<CompiledWorkflow, Box<dyn std::error::Error>>
{
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([vb_core::workflow::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::workflow::InputSlotKind::Any,
            constraint: vb_core::workflow::CompiledInputConstraint::required(),
        }]),
        name: Box::<str>::from("test_do_suspend"),
        digest: WorkflowDigest::from_bytes([0xDD; 32]),
        nodes: vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::Do {
                    action: vb_core::ids::ActionId::new(1),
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
    .map_err(|error| format!("workflow construction should succeed for valid parts: {error:?}"))?)
}

fn make_frame(
    workflow: &CompiledWorkflow,
    run_id: u64,
) -> std::result::Result<RunFrame, Box<dyn std::error::Error>> {
    Ok(new_run_frame(RunId::new(run_id), workflow)
        .map_err(|error| format!("frame creation should succeed: {error:?}"))?)
}

mod behavior_new_run_frame {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;

    #[test]
    fn given_valid_workflow_when_new_run_frame_then_returns_valid_frame()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = two_step_workflow(100)?;

        let frame = new_run_frame(RunId::new(1), &workflow);

        let frame = frame.map_err(|error| format!("frame should be created: {error:?}"))?;
        try_assert_eq!(frame.run_id(), RunId::new(1))?;
        try_assert_eq!(frame.pc(), workflow.entry())?;
        try_assert_eq!(frame.step_count(), 2)?;
        try_assert_eq!(frame.slot_count(), 1)?;
        try_assert_eq!(frame.executed(), 0)?;

        Ok(())
    }

    #[test]
    fn given_zero_slots_when_constructing_frame_then_returns_valid_frame()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let result = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 0);

        ensure!(
            result.is_ok(),
            "frame with 0 slots should be created successfully"
        )?;
        try_assert_eq!(
            result
                .map_err(|error| format!("fixture: {error:?}"))?
                .slot_count(),
            0
        )?;

        Ok(())
    }
}

mod behavior_run_until_blocked {
    use velvet_ballistics_workspace_tests::try_assert_eq;

    use super::*;

    #[test]
    fn given_two_step_workflow_when_run_until_blocked_then_finishes_with_result()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = two_step_workflow(42)?;
        let mut frame = make_frame(&workflow, 1)?;
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut frame, StepBudget::MAX, &mut store);

        let signal =
            result.map_err(|error| format!("run_until_blocked should not error: {error:?}"))?;
        try_assert_eq!(
            signal,
            EngineSignal::Finished(SlotValue::I64(42), Taint::Clean)
        )?;
        try_assert_eq!(frame.executed(), 2)?;

        Ok(())
    }

    #[test]
    fn given_three_step_workflow_when_run_until_blocked_then_finishes_correctly()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = three_step_workflow()?;
        let mut frame = make_frame(&workflow, 2)?;
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut frame, StepBudget::MAX, &mut store);

        let signal =
            result.map_err(|error| format!("run_until_blocked should not error: {error:?}"))?;
        try_assert_eq!(
            signal,
            EngineSignal::Finished(SlotValue::I64(42), Taint::Clean)
        )?;
        try_assert_eq!(frame.executed(), 3)?;

        Ok(())
    }

    #[test]
    fn given_workflow_with_zero_budget_when_run_until_blocked_then_returns_exhausted()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = two_step_workflow(42)?;
        let mut frame = make_frame(&workflow, 3)?;
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut frame, StepBudget::new(0), &mut store);

        let signal =
            result.map_err(|error| format!("run_until_blocked should not error: {error:?}"))?;
        try_assert_eq!(signal, EngineSignal::StepBudgetExhausted)?;
        try_assert_eq!(frame.executed(), 0)?;

        Ok(())
    }

    #[test]
    fn given_workflow_with_limited_budget_when_run_until_blocked_then_stops_at_budget()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = three_step_workflow()?;
        let mut frame = make_frame(&workflow, 4)?;
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut frame, StepBudget::new(2), &mut store);

        let signal =
            result.map_err(|error| format!("run_until_blocked should not error: {error:?}"))?;
        try_assert_eq!(signal, EngineSignal::StepBudgetExhausted)?;
        try_assert_eq!(frame.executed(), 2)?;
        try_assert_eq!(frame.pc(), StepIdx::new(2))?;

        Ok(())
    }

    #[test]
    fn given_workflow_with_exact_budget_when_run_until_blocked_then_finishes()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = two_step_workflow(99)?;
        let mut frame = make_frame(&workflow, 5)?;
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut frame, StepBudget::new(2), &mut store);

        let signal =
            result.map_err(|error| format!("run_until_blocked should not error: {error:?}"))?;
        try_assert_eq!(
            signal,
            EngineSignal::Finished(SlotValue::I64(99), Taint::Clean)
        )?;

        Ok(())
    }

    #[test]
    fn given_do_suspend_workflow_when_run_until_blocked_then_returns_awaiting_action()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = suspend_on_action_workflow()?;
        let mut frame = make_frame(&workflow, 6)?;
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut frame, StepBudget::MAX, &mut store);

        let signal =
            result.map_err(|error| format!("run_until_blocked should not error: {error:?}"))?;
        try_assert_eq!(signal, EngineSignal::AwaitingAction)?;
        try_assert_eq!(frame.executed(), 0)?;

        Ok(())
    }
}

mod behavior_drive_deterministic {
    use velvet_ballistics_workspace_tests::try_assert_eq;

    use super::*;

    #[test]
    fn given_workflow_when_drive_deterministic_then_consumes_budget()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = two_step_workflow(77)?;
        let mut frame = make_frame(&workflow, 7)?;
        let mut store = ValueStore::new();
        let mut budget = StepBudget::new(1);

        let result = drive_deterministic(&workflow, &mut frame, &mut budget, &mut store);

        let signal =
            result.map_err(|error| format!("drive_deterministic should not error: {error:?}"))?;
        try_assert_eq!(signal, EngineSignal::StepBudgetExhausted)?;
        try_assert_eq!(frame.executed(), 1)?;
        try_assert_eq!(budget.remaining(), 0)?;

        Ok(())
    }

    #[test]
    fn given_workflow_when_drive_deterministic_continues_while_budget_remains()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = two_step_workflow(77)?;
        let mut frame = make_frame(&workflow, 8)?;
        let mut store = ValueStore::new();
        let mut budget = StepBudget::new(10);

        let result = drive_deterministic(&workflow, &mut frame, &mut budget, &mut store);

        let signal =
            result.map_err(|error| format!("drive_deterministic should not error: {error:?}"))?;
        try_assert_eq!(
            signal,
            EngineSignal::Finished(SlotValue::I64(77), Taint::Clean)
        )?;
        try_assert_eq!(budget.remaining(), 8)?;

        Ok(())
    }
}

mod behavior_step_once {
    use velvet_ballistics_workspace_tests::try_assert_eq;

    use super::*;

    #[test]
    fn given_two_step_workflow_when_step_once_then_executes_first_step()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = two_step_workflow(55)?;
        let mut frame = make_frame(&workflow, 9)?;
        let mut store = ValueStore::new();

        let result = step_once(&workflow, &mut frame, &mut store);

        let signal = result.map_err(|error| format!("step_once should not error: {error:?}"))?;
        try_assert_eq!(signal, EngineSignal::Continue)?;
        try_assert_eq!(frame.pc(), StepIdx::new(1))?;
        try_assert_eq!(frame.executed(), 1)?;

        Ok(())
    }

    #[test]
    fn given_finish_step_when_step_once_then_returns_finished()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = two_step_workflow(55)?;
        let mut frame = make_frame(&workflow, 10)?;
        frame
            .write_slot(SlotIdx::new(0), SlotValue::I64(55))
            .map_err(|error| format!("slot write should succeed: {error:?}"))?;
        frame
            .set_pc(StepIdx::new(1))
            .map_err(|error| format!("set_pc should succeed: {error:?}"))?;
        let mut store = ValueStore::new();

        let result = step_once(&workflow, &mut frame, &mut store);

        let signal = result.map_err(|error| format!("step_once should not error: {error:?}"))?;
        try_assert_eq!(
            signal,
            EngineSignal::Finished(SlotValue::I64(55), Taint::Clean)
        )?;

        Ok(())
    }

    #[test]
    fn given_do_node_when_step_once_then_returns_awaiting_action()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = suspend_on_action_workflow()?;
        let mut frame = make_frame(&workflow, 11)?;
        let mut store = ValueStore::new();

        let result = step_once(&workflow, &mut frame, &mut store);

        let signal = result.map_err(|error| format!("step_once should not error: {error:?}"))?;
        try_assert_eq!(signal, EngineSignal::AwaitingAction)?;

        Ok(())
    }
}

mod behavior_slot_management {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn given_empty_frame_when_write_and_read_slot_then_roundtrips_correctly()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("slot_test"),
            digest: WorkflowDigest::from_bytes([0xFF; 32]),
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::BuildList {
                    items: Box::new([]),
                },
                Some(vb_core::SlotIdx::new(0)),
                None,
            )]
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
        .map_err(|error| format!("fixture operation: {error:?}"))?;
        let mut frame = make_frame(&workflow, 20)?;

        frame
            .write_slot(SlotIdx::new(0), SlotValue::I64(100))
            .map_err(|error| format!("write should succeed: {error:?}"))?;
        frame
            .write_slot(SlotIdx::new(1), SlotValue::Bool(true))
            .map_err(|error| format!("write should succeed: {error:?}"))?;

        try_assert_eq!(
            frame
                .read_slot(SlotIdx::new(0))
                .map_err(|error| format!("read should succeed: {error:?}"))?,
            &SlotValue::I64(100)
        )?;
        try_assert_eq!(
            frame
                .read_slot(SlotIdx::new(1))
                .map_err(|error| format!("read should succeed: {error:?}"))?,
            &SlotValue::Bool(true)
        )?;

        Ok(())
    }

    #[test]
    fn given_frame_when_read_uninitialized_slot_then_returns_error()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("slot_test"),
            digest: WorkflowDigest::from_bytes([0x11; 32]),
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::BuildList {
                    items: Box::new([]),
                },
                Some(vb_core::SlotIdx::new(0)),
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
        .map_err(|error| format!("fixture operation: {error:?}"))?;
        let frame = make_frame(&workflow, 21)?;

        let result = frame.read_slot(SlotIdx::new(0));

        ensure!(result.is_err())?;
        let err = result.err().ok_or("expected failure")?;
        ensure!(matches!(err, CoreError::SlotUninitialized { slot } if slot == SlotIdx::new(0)))?;

        Ok(())
    }

    #[test]
    fn given_frame_when_read_out_of_bounds_slot_then_returns_error()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("slot_test"),
            digest: WorkflowDigest::from_bytes([0x22; 32]),
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::BuildList {
                    items: Box::new([]),
                },
                Some(vb_core::SlotIdx::new(0)),
                None,
            )]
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
        .map_err(|error| format!("fixture operation: {error:?}"))?;
        let frame = make_frame(&workflow, 22)?;

        let result = frame.read_slot(SlotIdx::new(99));

        ensure!(result.is_err())?;
        let err = result.err().ok_or("expected failure")?;
        ensure!(matches!(err, CoreError::SlotOutOfBounds { slot } if slot == SlotIdx::new(99)))?;

        Ok(())
    }

    #[test]
    fn given_frame_when_write_and_read_taint_then_roundtrips()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("taint_test"),
            digest: WorkflowDigest::from_bytes([0x33; 32]),
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::BuildList {
                    items: Box::new([]),
                },
                Some(vb_core::SlotIdx::new(0)),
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
        .map_err(|error| format!("fixture operation: {error:?}"))?;
        let mut frame = make_frame(&workflow, 23)?;

        frame
            .write_slot(SlotIdx::new(0), SlotValue::Null)
            .map_err(|error| format!("write should succeed: {error:?}"))?;

        frame
            .write_taint(SlotIdx::new(0), Taint::Secret)
            .map_err(|error| format!("taint write should succeed: {error:?}"))?;

        let taint = frame
            .read_taint(SlotIdx::new(0))
            .map_err(|error| format!("taint read should succeed: {error:?}"))?;
        try_assert_eq!(taint, Taint::Secret)?;

        Ok(())
    }

    #[test]
    fn given_frame_when_write_taint_to_uninitialized_slot_then_returns_error()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("taint_test"),
            digest: WorkflowDigest::from_bytes([0x44; 32]),
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::BuildList {
                    items: Box::new([]),
                },
                Some(vb_core::SlotIdx::new(0)),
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
        .map_err(|error| format!("fixture operation: {error:?}"))?;
        let mut frame = make_frame(&workflow, 24)?;

        let result = frame.write_taint(SlotIdx::new(0), Taint::Secret);

        ensure!(result.is_err())?;
        let err = result.err().ok_or("expected failure")?;
        ensure!(matches!(err, CoreError::SlotUninitialized { slot } if slot == SlotIdx::new(0)))?;

        Ok(())
    }

    #[test]
    fn given_frame_when_overwrite_slot_then_new_value_replaces_old()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("overwrite_test"),
            digest: WorkflowDigest::from_bytes([0x55; 32]),
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::BuildList {
                    items: Box::new([]),
                },
                Some(vb_core::SlotIdx::new(0)),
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
        .map_err(|error| format!("fixture operation: {error:?}"))?;
        let mut frame = make_frame(&workflow, 25)?;

        frame
            .write_slot(SlotIdx::new(0), SlotValue::I64(10))
            .map_err(|error| format!("initial write should succeed: {error:?}"))?;

        frame
            .write_slot(SlotIdx::new(0), SlotValue::Bool(false))
            .map_err(|error| format!("overwrite should succeed: {error:?}"))?;

        try_assert_eq!(
            frame
                .read_slot(SlotIdx::new(0))
                .map_err(|error| format!("read should succeed: {error:?}"))?,
            &SlotValue::Bool(false)
        )?;

        Ok(())
    }
}

mod behavior_step_state_transitions {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn given_frame_when_mark_steps_through_state_machine_then_states_correct()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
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
                node(
                    StepIdx::new(2),
                    CompiledNodeKind::BuildList {
                        items: Box::new([]),
                    },
                    Some(vb_core::SlotIdx::new(0)),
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
        .map_err(|error| format!("fixture operation: {error:?}"))?;
        let mut frame = make_frame(&workflow, 30)?;

        try_assert_eq!(
            frame
                .step_state(StepIdx::new(0))
                .map_err(|error| format!("step_state should succeed: {error:?}"))?,
            StepState::Pending
        )?;
        try_assert_eq!(
            frame
                .step_state(StepIdx::new(1))
                .map_err(|error| format!("step_state should succeed: {error:?}"))?,
            StepState::Pending
        )?;
        try_assert_eq!(
            frame
                .step_state(StepIdx::new(2))
                .map_err(|error| format!("step_state should succeed: {error:?}"))?,
            StepState::Pending
        )?;

        frame
            .mark_running(StepIdx::new(0))
            .map_err(|error| format!("mark_running should succeed: {error:?}"))?;
        frame
            .mark_succeeded(StepIdx::new(0))
            .map_err(|error| format!("mark_succeeded should succeed: {error:?}"))?;

        try_assert_eq!(
            frame
                .step_state(StepIdx::new(0))
                .map_err(|error| format!("step_state should succeed: {error:?}"))?,
            StepState::Succeeded
        )?;

        frame
            .mark_running(StepIdx::new(1))
            .map_err(|error| format!("mark_running should succeed: {error:?}"))?;
        frame
            .mark_failed(StepIdx::new(1))
            .map_err(|error| format!("mark_failed should succeed: {error:?}"))?;

        try_assert_eq!(
            frame
                .step_state(StepIdx::new(1))
                .map_err(|error| format!("step_state should succeed: {error:?}"))?,
            StepState::Failed
        )?;

        Ok(())
    }

    #[test]
    fn given_frame_when_mark_step_out_of_bounds_then_returns_error()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("state_test"),
            digest: WorkflowDigest::from_bytes([0x77; 32]),
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::BuildList {
                    items: Box::new([]),
                },
                Some(vb_core::SlotIdx::new(0)),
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
        .map_err(|error| format!("fixture operation: {error:?}"))?;
        let mut frame = make_frame(&workflow, 31)?;

        let result = frame.mark_running(StepIdx::new(99));

        ensure!(result.is_err())?;

        Ok(())
    }

    #[test]
    fn given_frame_when_mark_terminal_state_then_transition_blocked()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("state_test"),
            digest: WorkflowDigest::from_bytes([0x88; 32]),
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::BuildList {
                    items: Box::new([]),
                },
                Some(vb_core::SlotIdx::new(0)),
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
        .map_err(|error| format!("fixture operation: {error:?}"))?;
        let mut frame = make_frame(&workflow, 32)?;

        frame
            .mark_running(StepIdx::new(0))
            .map_err(|error| format!("mark_running should succeed: {error:?}"))?;
        frame
            .mark_succeeded(StepIdx::new(0))
            .map_err(|error| format!("mark_succeeded should succeed: {error:?}"))?;

        let result = frame.mark_running(StepIdx::new(0));

        ensure!(result.is_err())?;
        let err = result.err().ok_or("expected failure")?;
        ensure!(
            matches!(err, CoreError::InternalInvariantViolation { reason } if reason.as_str() == "invalid_state_transition")
        )?;

        Ok(())
    }
}

mod behavior_run_frame_reinitialize {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;

    #[test]
    fn given_used_frame_when_reinitialize_then_resets_state()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = two_step_workflow(42)?;
        let mut frame = make_frame(&workflow, 40)?;

        let mut store = ValueStore::new();
        run_until_blocked(&workflow, &mut frame, StepBudget::MAX, &mut store)
            .map_err(|error| format!("run should succeed: {error:?}"))?;

        try_assert_eq!(frame.executed(), 2)?;

        let result = frame.reinitialize(RunId::new(99), StepIdx::new(0), 2, 1);

        result.map_err(|error| format!("reinitialize should succeed: {error:?}"))?;
        try_assert_eq!(frame.run_id(), RunId::new(99))?;
        try_assert_eq!(frame.pc(), StepIdx::new(0))?;
        try_assert_eq!(frame.executed(), 0)?;
        try_assert_eq!(
            frame
                .step_state(StepIdx::new(0))
                .map_err(|error| format!("step_state should succeed: {error:?}"))?,
            StepState::Pending
        )?;
        try_assert_eq!(
            frame
                .step_state(StepIdx::new(1))
                .map_err(|error| format!("step_state should succeed: {error:?}"))?,
            StepState::Pending
        )?;

        Ok(())
    }

    #[test]
    fn given_frame_when_reinitialize_with_different_dimensions_then_returns_error()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = two_step_workflow(42)?;
        let mut frame = make_frame(&workflow, 41)?;

        let result = frame.reinitialize(RunId::new(99), StepIdx::new(0), 3, 1);

        ensure!(result.is_err())?;

        Ok(())
    }

    #[test]
    fn given_frame_when_reinitialize_with_out_of_bounds_entry_then_returns_error()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = two_step_workflow(42)?;
        let mut frame = make_frame(&workflow, 42)?;

        let result = frame.reinitialize(RunId::new(99), StepIdx::new(99), 2, 1);

        ensure!(result.is_err())?;

        Ok(())
    }
}

mod behavior_engine_signals {
    use velvet_ballistics_workspace_tests::try_assert_eq;

    use super::*;

    #[test]
    fn given_workflow_when_execute_to_finish_then_signal_carries_correct_taint()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = two_step_workflow(42)?;
        let mut frame = make_frame(&workflow, 50)?;
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut frame, StepBudget::MAX, &mut store);

        let signal =
            result.map_err(|error| format!("run_until_blocked should succeed: {error:?}"))?;
        match signal {
            EngineSignal::Finished(value, taint) => {
                try_assert_eq!(value, SlotValue::I64(42))?;
                try_assert_eq!(taint, Taint::Clean)?;
            }
            _ => return Err(format!("Expected Finished signal, got {:?}", signal).into()),
        }

        Ok(())
    }

    #[test]
    fn given_do_workflow_when_step_once_then_awaiting_action_signal()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = suspend_on_action_workflow()?;
        let mut frame = make_frame(&workflow, 51)?;
        let mut store = ValueStore::new();

        let result = step_once(&workflow, &mut frame, &mut store);

        let signal = result.map_err(|error| format!("step_once should succeed: {error:?}"))?;
        try_assert_eq!(signal, EngineSignal::AwaitingAction)?;

        Ok(())
    }

    #[test]
    fn given_workflow_when_budget_exhausted_then_step_budget_exhausted_signal()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = three_step_workflow()?;
        let mut frame = make_frame(&workflow, 52)?;
        let mut store = ValueStore::new();

        let result = run_until_blocked(&workflow, &mut frame, StepBudget::new(0), &mut store);

        let signal =
            result.map_err(|error| format!("run_until_blocked should succeed: {error:?}"))?;
        try_assert_eq!(signal, EngineSignal::StepBudgetExhausted)?;

        Ok(())
    }
}

mod behavior_error_propagation {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn given_workflow_with_empty_nodes_when_validated_then_returns_error()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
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

        ensure!(result.is_err())?;

        Ok(())
    }
}

mod behavior_parallel_in_flight {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn given_frame_when_add_sub_parallel_in_flight_then_counts_correct()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("parallel_test"),
            digest: WorkflowDigest::from_bytes([0x99; 32]),
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::BuildList {
                    items: Box::new([]),
                },
                Some(vb_core::SlotIdx::new(0)),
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
        .map_err(|error| format!("fixture operation: {error:?}"))?;
        let mut frame = make_frame(&workflow, 70)?;

        try_assert_eq!(frame.parallel_in_flight(), 0)?;

        frame
            .add_parallel_in_flight(5)
            .map_err(|error| format!("add should succeed: {error:?}"))?;

        try_assert_eq!(frame.parallel_in_flight(), 5)?;

        frame
            .sub_parallel_in_flight(3)
            .map_err(|error| format!("sub should succeed: {error:?}"))?;

        try_assert_eq!(frame.parallel_in_flight(), 2)?;

        Ok(())
    }

    #[test]
    fn given_frame_when_parallel_in_flight_underflows_then_returns_error()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("parallel_test"),
            digest: WorkflowDigest::from_bytes([0xAA; 32]),
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::BuildList {
                    items: Box::new([]),
                },
                Some(vb_core::SlotIdx::new(0)),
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
        .map_err(|error| format!("fixture operation: {error:?}"))?;
        let mut frame = make_frame(&workflow, 71)?;

        let result = frame.sub_parallel_in_flight(1);

        ensure!(result.is_err())?;

        Ok(())
    }
}

mod behavior_slot_snapshots {
    use velvet_ballistics_workspace_tests::try_assert_eq;

    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn given_frame_with_written_slots_when_slots_snapshot_then_contains_all_values()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("snapshot_test"),
            digest: WorkflowDigest::from_bytes([0xBB; 32]),
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::BuildList {
                    items: Box::new([]),
                },
                Some(vb_core::SlotIdx::new(0)),
                None,
            )]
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
        .map_err(|error| format!("fixture operation: {error:?}"))?;
        let mut frame = make_frame(&workflow, 80)?;

        frame
            .write_slot(SlotIdx::new(0), SlotValue::I64(1))
            .map_err(|error| format!("write should succeed: {error:?}"))?;
        frame
            .write_slot(SlotIdx::new(2), SlotValue::Bool(true))
            .map_err(|error| format!("write should succeed: {error:?}"))?;

        let snapshot = frame.slots_snapshot();

        try_assert_eq!(snapshot.len(), 3)?;
        try_assert_eq!(
            *snapshot.first().ok_or("missing snapshot entry 0")?,
            Some(SlotValue::I64(1))
        )?;
        try_assert_eq!(*snapshot.get(1).ok_or("missing snapshot entry 1")?, None)?;
        try_assert_eq!(
            *snapshot.get(2).ok_or("missing snapshot entry 2")?,
            Some(SlotValue::Bool(true))
        )?;

        Ok(())
    }

    #[test]
    fn given_frame_when_initialized_slots_then_returns_only_written()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("snapshot_test"),
            digest: WorkflowDigest::from_bytes([0xCC; 32]),
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::BuildList {
                    items: Box::new([]),
                },
                Some(vb_core::SlotIdx::new(0)),
                None,
            )]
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
        .map_err(|error| format!("fixture operation: {error:?}"))?;
        let mut frame = make_frame(&workflow, 81)?;

        frame
            .write_slot(
                SlotIdx::new(1),
                SlotValue::Symbol(vb_core::ids::SymbolId::new(5)),
            )
            .map_err(|error| format!("write should succeed: {error:?}"))?;

        let initialized = frame
            .initialized_slots()
            .map_err(|error| format!("initialized_slots should succeed: {error:?}"))?;

        try_assert_eq!(initialized.len(), 1)?;
        try_assert_eq!(
            initialized.first().ok_or("missing initialized entry 0")?.0,
            SlotIdx::new(1)
        )?;
        try_assert_eq!(
            initialized.first().ok_or("missing initialized entry 0")?.1,
            SlotValue::Symbol(vb_core::ids::SymbolId::new(5))
        )?;
        try_assert_eq!(
            initialized.first().ok_or("missing initialized entry 0")?.2,
            Taint::Clean
        )?;

        Ok(())
    }
}

mod behavior_validate_compiled_workflow {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn given_valid_workflow_parts_when_validate_then_returns_ok()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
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

        ensure!(result.is_ok())?;

        Ok(())
    }

    #[test]
    fn given_workflow_with_empty_nodes_when_validate_then_returns_error()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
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

        ensure!(result.is_err())?;

        Ok(())
    }
}

mod behavior_taint_propagation {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn given_frame_when_write_slot_with_taint_then_both_set()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("taint_test"),
            digest: WorkflowDigest::from_bytes([0xEE; 32]),
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::BuildList {
                    items: Box::new([]),
                },
                Some(vb_core::SlotIdx::new(0)),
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
        .map_err(|error| format!("fixture operation: {error:?}"))?;
        let mut frame = make_frame(&workflow, 90)?;

        frame
            .write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(99), Taint::Secret)
            .map_err(|error| format!("write with taint should succeed: {error:?}"))?;

        try_assert_eq!(
            frame
                .read_slot(SlotIdx::new(0))
                .map_err(|error| format!("read should succeed: {error:?}"))?,
            &SlotValue::I64(99)
        )?;
        try_assert_eq!(
            frame
                .read_taint(SlotIdx::new(0))
                .map_err(|error| format!("taint read should succeed: {error:?}"))?,
            Taint::Secret
        )?;

        Ok(())
    }

    #[test]
    fn given_frame_when_write_taint_out_of_bounds_then_returns_error()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::<str>::from("taint_test"),
            digest: WorkflowDigest::from_bytes([0xFF; 32]),
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::BuildList {
                    items: Box::new([]),
                },
                Some(vb_core::SlotIdx::new(0)),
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
        .map_err(|error| format!("fixture operation: {error:?}"))?;
        let mut frame = make_frame(&workflow, 91)?;

        let result = frame.write_taint(SlotIdx::new(99), Taint::Secret);

        ensure!(result.is_err())?;

        Ok(())
    }
}

mod behavior_pc_manipulation {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;
    use vb_core::workflow::node;

    #[test]
    fn given_frame_when_set_pc_valid_then_pc_updated()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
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
                node(
                    StepIdx::new(4),
                    CompiledNodeKind::BuildList {
                        items: Box::new([]),
                    },
                    Some(vb_core::SlotIdx::new(0)),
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
        .map_err(|error| format!("fixture operation: {error:?}"))?;
        let mut frame = make_frame(&workflow, 100)?;

        let result = frame.set_pc(StepIdx::new(3));

        ensure!(result.is_ok())?;
        try_assert_eq!(frame.pc(), StepIdx::new(3))?;

        Ok(())
    }

    #[test]
    fn given_frame_when_set_pc_out_of_bounds_then_pc_unchanged()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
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
                node(
                    StepIdx::new(2),
                    CompiledNodeKind::BuildList {
                        items: Box::new([]),
                    },
                    Some(vb_core::SlotIdx::new(0)),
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
        .map_err(|error| format!("fixture operation: {error:?}"))?;
        let mut frame = make_frame(&workflow, 101)?;
        let original_pc = frame.pc();

        let result = frame.set_pc(StepIdx::new(99));

        ensure!(result.is_err())?;
        try_assert_eq!(frame.pc(), original_pc)?;

        Ok(())
    }
}
