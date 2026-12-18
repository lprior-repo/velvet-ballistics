use super::step_once;
use super::test_support::{
    ensure_equal, external_input, finish_node, nop_then_finish_workflow, test_frame,
};
use super::tests_basic::{ask_workflow, wait_workflow};
use crate::EngineSignal;
use crate::frame::StepState;
use crate::ids::{ActionId, SlotIdx, StepIdx, WorkflowDigest};
use crate::value::{ConstValue, SlotValue};
use crate::value_store::ValueStore;
use crate::workflow::{CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node};

#[test]
fn step_once_error_handler_jumps_to_body() -> Result<(), String> {
    let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: external_input(),
        name: Box::<str>::from("error_handler_test"),
        digest: WorkflowDigest::from_bytes([0xB1; 32]),
        nodes: vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::ErrorHandler {
                    body: StepIdx::new(1),
                    handler: StepIdx::new(2),
                    error_slot: None.into(),
                },
                None,
                None,
            ),
            finish_node(StepIdx::new(1)),
            finish_node(StepIdx::new(2)),
        ]
        .into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: vec![ConstValue::I64(1)].into_boxed_slice(),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
    .map_err(|e| e.to_string())?;
    let mut run = test_frame(&workflow)?;
    run.write_slot(SlotIdx::new(0), SlotValue::I64(1))
        .map_err(|e| e.to_string())?;
    let mut store = ValueStore::new();

    let result = step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;

    ensure_equal(result, EngineSignal::Continue)?;
    ensure_equal(run.pc(), StepIdx::new(1))
}

#[test]
fn step_once_awaiting_action_preserves_pc() -> Result<(), String> {
    let workflow = single_do_workflow("await_action_preserves_pc", [0x55; 32])?;
    let mut run = test_frame(&workflow)?;
    ensure_equal(run.pc(), StepIdx::new(0))?;
    let mut store = ValueStore::new();

    let result = step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;

    ensure_equal(result, EngineSignal::AwaitingAction)?;
    ensure_equal(run.pc(), StepIdx::new(0))?;
    ensure_equal(run.step_state(StepIdx::new(0)), Ok(StepState::Running))
}

#[test]
fn step_once_signal_maps_to_correct_state() -> Result<(), String> {
    use crate::value::Taint;
    let mut rows = include_str!("../../../tests/fixtures/core_signal.txt").lines();
    for path in [
        "Ask",
        "Do",
        "FinishClean",
        "FinishMissing",
        "FinishSecret",
        "Wait",
    ] {
        let workflow = match path {
            "Ask" => ask_workflow("signal_map_awaiting_ask", [0x88; 32])?,
            "Do" => single_do_workflow("signal_map_awaiting_action", [0x66; 32])?,
            "Wait" => wait_workflow("signal_map_awaiting_wait", [0x77; 32])?,
            _ => nop_then_finish_workflow()?,
        };
        let mut run = test_frame(&workflow)?;
        let mut store = ValueStore::new();
        if matches!(path, "FinishClean" | "FinishSecret") {
            let taint = if path == "FinishSecret" {
                Taint::Secret
            } else {
                Taint::Clean
            };
            run.write_slot_with_taint(SlotIdx::ZERO, SlotValue::I64(77), taint)
                .map_err(|e| e.to_string())?;
        }
        for turn in 0..=workflow.node_count() {
            let before = (turn == workflow.node_count()).then(|| run.checkpoint_v1());
            let pc = run.pc().get();
            let signal = match step_once(&workflow, &mut run, &mut store) {
                Ok(EngineSignal::Continue) => "Continue",
                Ok(EngineSignal::AwaitingAction) => "AwaitingAction",
                Ok(EngineSignal::AwaitingWait) => "AwaitingWait",
                Ok(EngineSignal::AwaitingAsk) => "AwaitingAsk",
                Ok(EngineSignal::Finished(SlotValue::I64(77), Taint::Clean)) => "Finished77Clean",
                Ok(EngineSignal::Finished(SlotValue::I64(77), Taint::Secret)) => "Finished77Secret",
                Err(crate::CoreError::SlotUninitialized {
                    slot: SlotIdx::ZERO,
                }) => "Missing0",
                Err(crate::CoreError::InternalInvariantViolation {
                    reason: crate::errors::InvariantKind::InvalidStateTransition,
                }) => "Invalid",
                other => return Err(format!("{path} unexpected core dispatch {other:?}")),
            };
            let first = run.step_state(StepIdx::ZERO).map_err(|e| e.to_string())?;
            let last = if workflow.node_count() == 1 {
                "-".into()
            } else {
                format!(
                    "{:?}",
                    run.step_state(StepIdx::new(1)).map_err(|e| e.to_string())?
                )
            };
            let row = format!(
                "{path}|{turn}|{pc}|{signal}|{}|{}|{first:?}|{last}",
                run.pc().get(),
                run.executed()
            );
            ensure_equal(rows.next(), Some(row.as_str()))?;
            if let Some(checkpoint) = before {
                ensure_equal(run.checkpoint_v1(), checkpoint)?;
            }
        }
    }
    ensure_equal(rows.next(), None)
}

fn single_do_workflow(name: &str, digest: [u8; 32]) -> Result<CompiledWorkflow, String> {
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: external_input(),
        name: Box::<str>::from(name),
        digest: WorkflowDigest::from_bytes(digest),
        nodes: vec![node(
            StepIdx::new(0),
            CompiledNodeKind::Do {
                action: ActionId::new(1),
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
    .map_err(|e| e.to_string())
}
