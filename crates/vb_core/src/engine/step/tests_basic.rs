use super::step_once;
use super::test_support::{ensure_equal, external_input, nop_then_finish_workflow, test_frame};
use crate::EngineSignal;
use crate::errors::{CompilePrimitive, EngineError};
use crate::frame::StepState;
use crate::ids::{ActionId, ConstIdx, FanoutLimit, MaxAttempts, SlotIdx, StepIdx, WorkflowDigest};
use crate::value::{ConstValue, SlotValue, Taint};
use crate::value_store::ValueStore;
use crate::workflow::{CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node};
use crate::{StepBudget, run_until_blocked};

#[test]
fn step_once_nop_advances_pc_and_returns_continue() -> Result<(), String> {
    let workflow = nop_then_finish_workflow()?;
    let mut run = test_frame(&workflow)?;
    run.write_slot(SlotIdx::new(0), SlotValue::I64(42))
        .map_err(|e| e.to_string())?;
    let mut store = ValueStore::new();

    let result = step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;

    ensure_equal(result, EngineSignal::Continue)?;
    ensure_equal(run.pc(), StepIdx::new(1))?;
    ensure_equal(run.step_state(StepIdx::new(0)), Ok(StepState::Succeeded))
}

#[test]
fn step_once_finish_returns_finished_with_value_and_taint() -> Result<(), String> {
    let workflow = nop_then_finish_workflow()?;
    let mut run = test_frame(&workflow)?;
    run.set_pc(StepIdx::new(1)).map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(42), Taint::Clean)
        .map_err(|e| e.to_string())?;
    let mut store = ValueStore::new();

    let result = step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;

    ensure_equal(
        result,
        EngineSignal::Finished(SlotValue::I64(42), Taint::Clean),
    )?;
    ensure_equal(run.step_state(StepIdx::new(1)), Ok(StepState::Succeeded))
}

#[test]
fn step_once_do_returns_awaiting_action() -> Result<(), String> {
    let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: external_input(),
        name: Box::<str>::from("do_test"),
        digest: WorkflowDigest::from_bytes([0x22; 32]),
        nodes: vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::Do {
                    action: ActionId::new(5),
                    input: SlotIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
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
    .map_err(|e| e.to_string())?;
    let mut run = test_frame(&workflow)?;
    let mut store = ValueStore::new();

    let result = step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;

    ensure_equal(result, EngineSignal::AwaitingAction)
}

#[test]
fn step_once_wait_returns_awaiting_wait() -> Result<(), String> {
    let workflow = wait_workflow("wait_test", [0x33; 32])?;
    let mut run = test_frame(&workflow)?;
    let mut store = ValueStore::new();

    let result = step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;

    ensure_equal(result, EngineSignal::AwaitingWait)?;
    ensure_equal(run.step_state(StepIdx::new(0)), Ok(StepState::Waiting))
}

#[test]
fn step_once_ask_returns_awaiting_ask() -> Result<(), String> {
    let workflow = ask_workflow("ask_test", [0x44; 32])?;
    let mut run = test_frame(&workflow)?;
    let mut store = ValueStore::new();

    let result = step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;

    ensure_equal(result, EngineSignal::AwaitingAsk)?;
    ensure_equal(run.step_state(StepIdx::new(0)), Ok(StepState::Asking))
}

#[test]
fn step_once_jump_advances_pc_to_target() -> Result<(), String> {
    let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: external_input(),
        name: Box::<str>::from("jump_test"),
        digest: WorkflowDigest::from_bytes([0x55; 32]),
        nodes: vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::Jump {
                    target: StepIdx::new(1),
                },
                None,
                None,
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
    .map_err(|e| e.to_string())?;
    let mut run = test_frame(&workflow)?;
    let mut store = ValueStore::new();

    let result = step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;

    ensure_equal(result, EngineSignal::Continue)?;
    ensure_equal(run.pc(), StepIdx::new(1))
}

fn unsupported_kind_workflow(
    name: &str,
    digest: [u8; 32],
    kind: CompiledNodeKind,
) -> CompiledWorkflow {
    CompiledWorkflow::from_parts_unchecked(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: external_input(),
        name: Box::<str>::from(name),
        digest: WorkflowDigest::from_bytes(digest),
        nodes: vec![
            node(StepIdx::new(0), kind, None, Some(StepIdx::new(1))),
            node(StepIdx::new(1), CompiledNodeKind::Nop, None, None),
        ]
        .into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: vec![ConstValue::I64(0)].into_boxed_slice(),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
}

fn assert_unsupported_at(workflow: &CompiledWorkflow, step: StepIdx) -> Result<(), String> {
    let mut run = test_frame(workflow)?;
    run.set_pc(step).map_err(|e| e.to_string())?;
    let mut store = ValueStore::new();

    match step_once(workflow, &mut run, &mut store) {
        Err(EngineError::UnsupportedPrimitive { primitive }) => {
            ensure_equal(primitive, CompilePrimitive::NotYetImplemented)?;
            ensure_equal(primitive.as_str(), "not_yet_implemented")?;
        }
        other => return Err(format!("unexpected result: {other:?}")),
    }
    ensure_equal(run.step_state(step), Ok(StepState::Failed))?;
    ensure_equal(run.pc(), step)
}

fn assert_unsupported_primitive(kind: CompiledNodeKind) -> Result<(), String> {
    let workflow = unsupported_kind_workflow("unsupported_primitive", [0x77; 32], kind);
    assert_unsupported_at(&workflow, StepIdx::new(0))
}

#[test]
fn step_once_for_each_start_returns_unsupported_primitive() -> Result<(), String> {
    assert_unsupported_primitive(CompiledNodeKind::ForEachStart {
        input: SlotIdx::new(0),
        item_slot: SlotIdx::new(1),
        limit: FanoutLimit::new(4),
        body: StepIdx::new(1),
        done: StepIdx::new(1),
    })
}

#[test]
fn step_once_repeat_start_returns_unsupported_primitive() -> Result<(), String> {
    assert_unsupported_primitive(CompiledNodeKind::RepeatStart {
        max_attempts: MaxAttempts::try_new(3).map_err(|e| e.to_string())?,
        body: StepIdx::new(1),
        done: StepIdx::new(1),
    })
}

#[test]
fn step_once_together_start_returns_unsupported_primitive() -> Result<(), String> {
    assert_unsupported_primitive(CompiledNodeKind::TogetherStart {
        branches: vec![StepIdx::new(1)].into_boxed_slice(),
        join: StepIdx::new(1),
    })
}

#[test]
fn step_once_collect_start_returns_unsupported_primitive() -> Result<(), String> {
    assert_unsupported_primitive(CompiledNodeKind::CollectStart {
        source: SlotIdx::new(0),
        limit: FanoutLimit::new(4),
        page_size: 1,
        body: StepIdx::new(1),
        done: StepIdx::new(1),
    })
}

#[test]
fn step_once_reduce_start_returns_unsupported_primitive() -> Result<(), String> {
    assert_unsupported_primitive(CompiledNodeKind::ReduceStart {
        limit: 4,
        input: SlotIdx::new(0),
        accumulator: SlotIdx::new(1),
        initial: ConstIdx::new(0),
        body: StepIdx::new(1),
        done: StepIdx::new(1),
    })
}

#[test]
fn step_once_retry_check_returns_unsupported_primitive() -> Result<(), String> {
    assert_unsupported_primitive(CompiledNodeKind::RetryCheck {
        policy_slot: SlotIdx::new(0),
        body: StepIdx::new(1),
        exhausted: StepIdx::new(1),
    })
}

#[test]
fn step_once_ask_resume_returns_unsupported_primitive() -> Result<(), String> {
    assert_unsupported_primitive(CompiledNodeKind::AskResume {
        answer: SlotIdx::new(0),
    })
}

#[test]
fn step_once_concurrent_lane_end_returns_unsupported_primitive() -> Result<(), String> {
    assert_unsupported_at(&concurrent_lane_end_workflow(), StepIdx::new(1))
}

fn concurrent_lane_end_workflow() -> CompiledWorkflow {
    CompiledWorkflow::from_parts_unchecked(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: external_input(),
        name: Box::<str>::from("concurrent_lane_end_test"),
        digest: WorkflowDigest::from_bytes([0x88; 32]),
        nodes: vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::TogetherConcurrentStart {
                    branches: vec![StepIdx::new(1)].into_boxed_slice(),
                    join: StepIdx::new(2),
                },
                None,
                None,
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::ConcurrentLaneEnd {
                    owner: StepIdx::new(0),
                    result: None,
                },
                None,
                None,
            ),
            node(
                StepIdx::new(2),
                CompiledNodeKind::ConcurrentGroupJoin {
                    owner: StepIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(3)),
            ),
            node(StepIdx::new(3), CompiledNodeKind::Nop, None, None),
        ]
        .into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: vec![ConstValue::I64(0)].into_boxed_slice(),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
}

#[test]
fn run_until_blocked_propagates_unsupported_primitive() -> Result<(), String> {
    let workflow = unsupported_kind_workflow(
        "unsupported_propagation",
        [0x99; 32],
        CompiledNodeKind::AskResume {
            answer: SlotIdx::new(0),
        },
    );
    let mut run = test_frame(&workflow)?;
    let mut store = ValueStore::new();

    match run_until_blocked(&workflow, &mut run, StepBudget::MAX, &mut store) {
        Err(EngineError::UnsupportedPrimitive { primitive }) => {
            ensure_equal(primitive, CompilePrimitive::NotYetImplemented)?;
        }
        other => return Err(format!("unexpected result: {other:?}")),
    }
    ensure_equal(run.step_state(StepIdx::new(0)), Ok(StepState::Failed))
}

pub(super) fn wait_workflow(name: &str, digest: [u8; 32]) -> Result<CompiledWorkflow, String> {
    single_node_workflow(
        name,
        digest,
        CompiledNodeKind::WaitUntil {
            deadline_slot: SlotIdx::new(0),
        },
    )
}

pub(super) fn ask_workflow(name: &str, digest: [u8; 32]) -> Result<CompiledWorkflow, String> {
    single_node_workflow(
        name,
        digest,
        CompiledNodeKind::Ask {
            prompt: SlotIdx::new(0),
            timeout_slot: None.into(),
        },
    )
}

fn single_node_workflow(
    name: &str,
    digest: [u8; 32],
    kind: CompiledNodeKind,
) -> Result<CompiledWorkflow, String> {
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: external_input(),
        name: Box::<str>::from(name),
        digest: WorkflowDigest::from_bytes(digest),
        nodes: vec![node(StepIdx::new(0), kind, None, None)].into_boxed_slice(),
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
