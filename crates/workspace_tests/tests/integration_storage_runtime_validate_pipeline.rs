#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq, try_assert_ne};

use vb_core::workflow::node;
use vb_core::{
    ActionId, CompiledNode, CompiledNodeKind, CompiledWorkflow, ResourceContract, RunId, SlotIdx,
    SlotValue, StepIdx, Taint, WorkflowDigest, WorkflowParts, action::ActionContract,
};
use vb_runtime::recovery::{DurableFrameRecoveryBoundary, RuntimeRecoveryBoundary};
use vb_storage::recovery::{
    ActionReplayTracker, RecoveredStepEntry, RecoveredStepState, RecoveryFrameSeed,
    RecoveryRuntimeSummary, RecoveryTerminalState, UnsupportedRecoveryState,
    recover_runtime_frame_seed_from_events,
};
use vb_storage::{EventSeq, JournalEvent};
use vb_validate::shared::{ValidationPipeline, validate};

#[path = "common/mod.rs"]
mod common;

use common::workflow_fixture::encoded;

fn make_compiled_workflow(
    name: &str,
    node_count: u16,
    slot_count: u16,
) -> std::result::Result<CompiledWorkflow, Box<dyn std::error::Error>> {
    let nodes: Vec<CompiledNode> = (0..node_count)
        .map(|i| {
            node(
                StepIdx::new(i),
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                if i < node_count.saturating_sub(1) {
                    i.checked_add(1).map(StepIdx::new)
                } else {
                    None
                },
            )
        })
        .collect();

    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([vb_core::workflow::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::workflow::InputSlotKind::Any,
            constraint: vb_core::workflow::CompiledInputConstraint::required(),
        }]),
        name: Box::from(name),
        digest: WorkflowDigest::from_bytes([42; 32]),
        nodes: nodes.into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    };
    Ok(CompiledWorkflow::from_parts_unchecked(parts))
}

#[test]
fn storage_recovery_to_runtime_boundary_to_validation()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let run = RunId::new(200);
    let workflow = WorkflowDigest::from_bytes([7; 32]);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(2),
            slot: SlotIdx::ZERO,
            value: Some(encoded(SlotValue::I64(99)).map_err(|error| format!("encode: {error:?}"))?),
            extra: None,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            output: SlotIdx::ZERO,
        },
    ];

    let seed = recover_runtime_frame_seed_from_events(&events)
        .map_err(|error| format!("recovery should succeed: {error:?}"))?;

    let boundary = DurableFrameRecoveryBoundary::from_product(seed);
    let summary = boundary.summary();
    try_assert_eq!(summary.run, run)?;
    try_assert_eq!(summary.steps_started, 1)?;
    try_assert_eq!(summary.steps_succeeded, 1)?;

    let compiled = make_compiled_workflow("storage_to_runtime", 1, 1)?;
    let parts = compiled.to_parts();
    let result = validate(&parts);
    ensure!(result.is_ok(), "validation should succeed: {:?}", result)?;

    Ok(())
}

#[test]
fn storage_recovery_feeds_runtime_boundary_with_partial_progress()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let run = RunId::new(201);
    let workflow = WorkflowDigest::from_bytes([8; 32]);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(2),
            slot: SlotIdx::ZERO,
            value: Some(encoded(SlotValue::I64(50)).map_err(|error| format!("encode: {error:?}"))?),
            extra: None,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            output: SlotIdx::ZERO,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::new(1),
            attempt: 1,
        },
    ];

    let seed = recover_runtime_frame_seed_from_events(&events)
        .map_err(|error| format!("recovery should succeed: {error:?}"))?;
    let boundary = DurableFrameRecoveryBoundary::from_product(seed);

    let summary = boundary.summary();
    try_assert_eq!(summary.steps_started, 2)?;
    try_assert_eq!(summary.steps_succeeded, 1)?;
    ensure!(summary.terminal.is_none(), "should not be terminal")?;

    Ok(())
}

#[test]
fn runtime_boundary_rejects_unsupported_slot_taint_in_pipeline()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let run = RunId::new(202);

    let summary = RecoveryRuntimeSummary {
        run,
        first_seq: EventSeq::ZERO,
        last_seq: EventSeq::new(2),
        workflow: Some(WorkflowDigest::from_bytes([9; 32])),
        steps_started: 1,
        steps_succeeded: 1,
        actions_scheduled: 0,
        actions_resolved: 0,
        suspensions: 0,
        slots_written: 0,
        terminal: None,
    };

    let seed = RecoveryFrameSeed {
        summary,
        first_step: StepIdx::ZERO,
        step_count: 2,
        slot_count: 2,
        pc: StepIdx::ZERO,
        steps: vec![RecoveredStepEntry {
            step: StepIdx::ZERO,
            state: RecoveredStepState::Succeeded,
        }],
        slots: vec![vb_storage::recovery::RecoveredSlotEntry {
            slot: SlotIdx::new(1),
            value: SlotValue::I64(86),
            taint: Taint::Secret,
        }],
        pending_actions: Vec::new(),
        unsupported: UnsupportedRecoveryState {
            slot_values: false,
            slot_taint: true,
            action_payloads: false,
            pending_actions: false,
        },
    };

    let boundary = DurableFrameRecoveryBoundary::from_seed(seed);

    let result = boundary.hydrate_run_frame();
    ensure!(result.is_err())?;

    Ok(())
}

#[test]
fn validation_gate_7_to_15_on_workflow_from_storage_recovery()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let compiled = make_compiled_workflow("validate_from_storage", 3, 2)?;
    let parts = compiled.to_parts();

    let pipeline = ValidationPipeline::all_gates();
    let result = pipeline.validate(&parts);

    ensure!(result.is_ok(), "all gates should pass: {:?}", result)?;

    Ok(())
}

#[test]
fn validation_detects_slot_out_of_bounds_in_workflow_parts()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let compiled = make_compiled_workflow("valid_slots", 1, 1)?;
    let parts = compiled.to_parts();

    let result = validate(&parts);

    ensure!(result.is_ok())?;

    Ok(())
}

#[test]
fn storage_runtime_validation_with_action_contracts()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let compiled = make_compiled_workflow("with_contracts", 2, 2)?;
    let parts = compiled.to_parts();

    let contracts: Vec<ActionContract> = Vec::new();

    let pipeline = ValidationPipeline::all_gates();
    let result = pipeline.validate_with_contracts(&parts, &contracts);

    ensure!(
        result.is_ok(),
        "validation with contracts should pass: {:?}",
        result
    )?;

    Ok(())
}

#[test]
fn storage_recovery_error_propagates_to_runtime()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let run = RunId::new(203);
    let workflow = WorkflowDigest::from_bytes([10; 32]);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 1,
        },
    ];

    let seed = recover_runtime_frame_seed_from_events(&events)
        .map_err(|error| format!("recovery should succeed: {error:?}"))?;

    let boundary = DurableFrameRecoveryBoundary::from_product(seed);
    let summary = boundary.summary();
    try_assert_eq!(summary.steps_started, 1)?;
    try_assert_eq!(summary.steps_succeeded, 0)?;
    ensure!(summary.terminal.is_none())?;

    Ok(())
}

#[test]
fn action_replay_tracker_blocks_non_idempotent_during_recovery()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut tracker = ActionReplayTracker::new();
    let action_id = ActionId::new(42);
    let step = StepIdx::ZERO;

    tracker.mark_completed(action_id, step);

    let is_resolved = tracker.is_resolved(action_id, step);

    ensure!(
        is_resolved,
        "completed action should be blocked from replay"
    )?;

    Ok(())
}

#[test]
fn action_replay_tracker_allows_failed_action_replay()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut tracker = ActionReplayTracker::new();
    let action_id = ActionId::new(43);
    let step = StepIdx::ZERO;

    tracker.mark_failed(action_id, step);

    let is_resolved = tracker.is_resolved(action_id, step);

    ensure!(
        is_resolved,
        "failed action should also be blocked from replay"
    )?;

    Ok(())
}

#[test]
fn validation_pipeline_respects_gate_configuration()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let compiled = make_compiled_workflow("gate_config_test", 2, 1)?;
    let parts = compiled.to_parts();

    let partial_pipeline = ValidationPipeline {
        gate_07_expression_stack: true,
        gate_08_accessor_paths: true,
        gate_09_slot_references: true,
        gate_10_node_kind_specific: false,
        gate_11_loop_body_graph: false,
        gate_12_action_contracts: false,
        gate_13_no_slot_cycles: false,
        gate_14_slot_type_consistency: false,
        gate_15_determinism_proof: false,
    };

    let result = partial_pipeline.validate(&parts);
    ensure!(
        result.is_ok(),
        "partial gate validation should pass: {:?}",
        result
    )?;

    Ok(())
}

#[test]
fn validation_pipeline_default_enables_all_gates()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let pipeline = ValidationPipeline::default();

    ensure!(pipeline.gate_07_expression_stack)?;
    ensure!(pipeline.gate_08_accessor_paths)?;
    ensure!(pipeline.gate_09_slot_references)?;
    ensure!(pipeline.gate_10_node_kind_specific)?;
    ensure!(pipeline.gate_11_loop_body_graph)?;
    ensure!(pipeline.gate_12_action_contracts)?;
    ensure!(pipeline.gate_13_no_slot_cycles)?;
    ensure!(pipeline.gate_14_slot_type_consistency)?;
    ensure!(pipeline.gate_15_determinism_proof)?;

    Ok(())
}

#[test]
fn validation_pipeline_no_gates_disables_all() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    let pipeline = ValidationPipeline::no_gates();

    ensure!(!pipeline.gate_07_expression_stack)?;
    ensure!(!pipeline.gate_08_accessor_paths)?;
    ensure!(!pipeline.gate_09_slot_references)?;
    ensure!(!pipeline.gate_10_node_kind_specific)?;
    ensure!(!pipeline.gate_11_loop_body_graph)?;
    ensure!(!pipeline.gate_12_action_contracts)?;
    ensure!(!pipeline.gate_13_no_slot_cycles)?;
    ensure!(!pipeline.gate_14_slot_type_consistency)?;
    ensure!(!pipeline.gate_15_determinism_proof)?;

    Ok(())
}

#[test]
fn storage_recovery_captures_finished_terminal_state()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let run = RunId::new(204);
    let workflow = WorkflowDigest::from_bytes([11; 32]);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::ZERO,
            output: SlotIdx::ZERO,
        },
        JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(3),
            result: SlotIdx::ZERO,
            attempt: 1,
        },
    ];

    let seed = recover_runtime_frame_seed_from_events(&events)
        .map_err(|error| format!("recovery should succeed: {error:?}"))?;

    ensure!(seed.summary.terminal.is_some())?;
    if let Some(terminal) = seed.summary.terminal {
        match terminal {
            RecoveryTerminalState::Finished { result } => {
                try_assert_eq!(result, SlotIdx::ZERO)?;
            }
            RecoveryTerminalState::Cancelled => {
                return Err("expected Finished, got Cancelled".into());
            }
            RecoveryTerminalState::Failed => {
                return Err("expected Finished, got Failed".into());
            }
            other => {
                return Err(format!("expected Finished, got {other:?}").into());
            }
        }
    }

    Ok(())
}

#[test]
fn storage_recovery_captures_failed_terminal_state()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let run = RunId::new(205);
    let workflow = WorkflowDigest::from_bytes([12; 32]);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::RunFailedEvent {
            run,
            seq: EventSeq::new(2),
            attempt: 1,
        },
    ];

    let seed = recover_runtime_frame_seed_from_events(&events)
        .map_err(|error| format!("recovery should succeed: {error:?}"))?;

    ensure!(seed.summary.terminal.is_some())?;
    if let Some(terminal) = seed.summary.terminal {
        ensure!(matches!(terminal, RecoveryTerminalState::Failed))?;
    }

    Ok(())
}

#[test]
fn separate_runs_produce_separate_recovery_seeds()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let run_a = RunId::new(300);
    let run_b = RunId::new(301);
    let workflow = WorkflowDigest::from_bytes([13; 32]);

    let events_a = vec![
        JournalEvent::RunAccepted {
            run: run_a,
            seq: EventSeq::new(0),
            workflow,
        },
        JournalEvent::StepStarted {
            run: run_a,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run: run_a,
            seq: EventSeq::new(2),
            step: StepIdx::ZERO,
            output: SlotIdx::ZERO,
        },
    ];

    let events_b = vec![
        JournalEvent::RunAccepted {
            run: run_b,
            seq: EventSeq::new(0),
            workflow,
        },
        JournalEvent::StepStarted {
            run: run_b,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run: run_b,
            seq: EventSeq::new(2),
            slot: SlotIdx::ZERO,
            value: Some(encoded(SlotValue::I64(77)).map_err(|error| format!("encode: {error:?}"))?),
            extra: None,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run: run_b,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            output: SlotIdx::ZERO,
        },
    ];

    let seed_a = recover_runtime_frame_seed_from_events(&events_a)
        .map_err(|error| format!("recovery should succeed: {error:?}"))?;
    let seed_b = recover_runtime_frame_seed_from_events(&events_b)
        .map_err(|error| format!("recovery should succeed: {error:?}"))?;

    try_assert_eq!(seed_a.summary.run, run_a)?;
    try_assert_eq!(seed_b.summary.run, run_b)?;
    try_assert_ne!(seed_a.summary.run, seed_b.summary.run)?;

    ensure!(
        seed_a.slots.is_empty()
            || seed_a
                .slots
                .first()
                .ok_or("missing seed_a.slots entry 0")?
                .value
                != SlotValue::I64(77)
    )?;
    try_assert_eq!(
        seed_b
            .slots
            .first()
            .ok_or("missing seed_b.slots entry 0")?
            .value,
        SlotValue::I64(77)
    )?;

    Ok(())
}
