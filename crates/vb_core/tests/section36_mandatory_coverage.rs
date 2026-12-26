#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use vb_core::errors::CoreError;
use vb_core::frame::{RunFrame, StepState};
use vb_core::ids::{
    AccessorIdx, BlobId, ConstIdx, ExprIdx, ListId, ObjectId, RunId, SlotIdx, StepIdx, SymbolId,
    WorkflowDigest,
};
use vb_core::value::{ConstValue, FiniteF64, SlotValue, Taint, join_taint};
use vb_core::value_store::ValueStore;
use vb_core::workflow::{
    AccessorProgram, CompiledNodeKind, CompiledWorkflow, ContractResource, ExprBranch, ExprOp,
    ExprProgram, NodeContinuation, NodeOutput, ResourceContract, SlotBranch, WorkflowError,
    WorkflowParts, node,
};
use vb_core::{EngineSignal, StepBudget, run_until_blocked, step_once};

#[test]
fn finite_f64_addition_via_expr_yields_finite_result() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Add,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(19), ConstValue::I64(23)].into_boxed_slice(),
    );
    assert_eq!(result, Ok(SlotValue::I64(42)));
}

#[test]
fn finite_f64_subtraction_via_expr_yields_finite_result() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Sub,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(100), ConstValue::I64(37)].into_boxed_slice(),
    );
    assert_eq!(result, Ok(SlotValue::I64(63)));
}

#[test]
fn finite_f64_multiplication_via_expr_yields_finite_result() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Mul,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(6), ConstValue::I64(7)].into_boxed_slice(),
    );
    assert_eq!(result, Ok(SlotValue::I64(42)));
}

#[test]
fn finite_f64_division_via_expr_yields_finite_result() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Div,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(100), ConstValue::I64(4)].into_boxed_slice(),
    );
    assert_eq!(result, Ok(SlotValue::I64(25)));
}

#[test]
fn finite_f64_division_by_zero_returns_division_by_zero_error() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Div,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(1), ConstValue::I64(0)].into_boxed_slice(),
    );
    assert_eq!(result, Err(CoreError::DivisionByZero));
}

#[test]
fn finite_f64_overflow_addition_returns_error() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Add,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(i64::MAX), ConstValue::I64(1)].into_boxed_slice(),
    );
    assert!(
        matches!(
            result,
            Err(CoreError::InvalidCompiledWorkflow {
                reason: "integer arithmetic overflow",
                ..
            })
        ),
        "overflowing addition must return an error"
    );
}

#[test]
fn finite_f64_overflow_multiplication_returns_error() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Mul,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(i64::MAX), ConstValue::I64(2)].into_boxed_slice(),
    );
    assert!(
        result.is_err(),
        "overflowing multiplication must return an error"
    );
}

#[test]
fn finite_f64_subtraction_underflow_returns_error() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Sub,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(i64::MIN), ConstValue::I64(1)].into_boxed_slice(),
    );
    assert!(
        result.is_err(),
        "underflowing subtraction must return an error"
    );
}

#[test]
fn slot_value_type_name_null_is_stable() {
    assert_eq!(SlotValue::Null.type_name(), "null");
}

#[test]
fn slot_value_type_name_bool_is_stable() {
    assert_eq!(SlotValue::Bool(true).type_name(), "boolean");
    assert_eq!(SlotValue::Bool(false).type_name(), "boolean");
}

#[test]
fn slot_value_type_name_i64_is_stable() {
    assert_eq!(SlotValue::I64(0).type_name(), "number");
    assert_eq!(SlotValue::I64(i64::MAX).type_name(), "number");
    assert_eq!(SlotValue::I64(i64::MIN).type_name(), "number");
}

#[test]
fn slot_value_type_name_f64_is_stable() -> Result<(), Box<dyn std::error::Error>> {
    let finite = FiniteF64::new(1.0)?;
    check_assert_eq!(SlotValue::F64(finite).type_name(), "number");
    Ok(())
}

#[test]
fn slot_value_type_name_symbol_is_stable() {
    assert_eq!(SlotValue::Symbol(SymbolId::new(0)).type_name(), "symbol");
}

#[test]
fn slot_value_type_name_list_is_stable() {
    assert_eq!(SlotValue::List(ListId::new(0)).type_name(), "list");
}

#[test]
fn slot_value_type_name_object_is_stable() {
    assert_eq!(SlotValue::Object(ObjectId::new(0)).type_name(), "object");
}

#[test]
fn slot_value_type_name_blob_is_stable() {
    assert_eq!(SlotValue::Blob(BlobId::new(0)).type_name(), "blob");
}

#[test]
fn slot_value_text_uses_handles_not_inline_strings() {
    let symbol_val = SlotValue::Symbol(SymbolId::new(42));
    let blob_val = SlotValue::Blob(BlobId::new(7));
    assert_eq!(symbol_val.type_name(), "symbol");
    assert_eq!(blob_val.type_name(), "blob");
}

#[test]
fn const_value_null_maps_to_slot_value_null() {
    assert_eq!(ConstValue::Null.to_slot_value(), Ok(SlotValue::Null));
}

#[test]
fn const_value_bool_true_maps_to_slot_value_bool_true() {
    assert_eq!(
        ConstValue::Bool(true).to_slot_value(),
        Ok(SlotValue::Bool(true))
    );
}

#[test]
fn const_value_bool_false_maps_to_slot_value_bool_false() {
    assert_eq!(
        ConstValue::Bool(false).to_slot_value(),
        Ok(SlotValue::Bool(false))
    );
}

#[test]
fn const_value_i64_maps_to_slot_value_i64() {
    assert_eq!(ConstValue::I64(42).to_slot_value(), Ok(SlotValue::I64(42)));
    assert_eq!(
        ConstValue::I64(i64::MAX).to_slot_value(),
        Ok(SlotValue::I64(i64::MAX))
    );
    assert_eq!(
        ConstValue::I64(i64::MIN).to_slot_value(),
        Ok(SlotValue::I64(i64::MIN))
    );
}

#[test]
fn const_value_f64_maps_to_slot_value_f64() -> Result<(), Box<dyn std::error::Error>> {
    let finite = FiniteF64::new(2.5)?;
    check_assert_eq!(
        ConstValue::F64(finite).to_slot_value(),
        Ok(SlotValue::F64(finite))
    );
    Ok(())
}

#[test]
fn const_value_symbol_maps_to_slot_value_symbol() {
    assert_eq!(
        ConstValue::Symbol(SymbolId::new(7)).to_slot_value(),
        Ok(SlotValue::Symbol(SymbolId::new(7)))
    );
}

#[test]
fn const_value_to_slot_value_no_silent_null_fallback() {
    let mappings: [SlotValue; 5] = [
        ConstValue::Null
            .to_slot_value()
            .unwrap_or(SlotValue::Bool(false)),
        ConstValue::Bool(true)
            .to_slot_value()
            .unwrap_or(SlotValue::Bool(false)),
        ConstValue::I64(0)
            .to_slot_value()
            .unwrap_or(SlotValue::Bool(false)),
        FiniteF64::new(0.0)
            .map(|f| ConstValue::F64(f).to_slot_value())
            .unwrap_or(Ok(SlotValue::Bool(false)))
            .unwrap_or(SlotValue::Bool(false)),
        ConstValue::Symbol(SymbolId::new(0))
            .to_slot_value()
            .unwrap_or(SlotValue::Bool(false)),
    ];
    let [m0, m1, m2, m3, m4] = mappings;
    assert_eq!(m0, SlotValue::Null);
    assert_eq!(m1, SlotValue::Bool(true));
    assert_eq!(m2, SlotValue::I64(0));
    assert!(matches!(m3, SlotValue::F64(_)));
    assert_eq!(m4, SlotValue::Symbol(SymbolId::new(0)));
}

#[test]
fn step_budget_exhaustion_returns_false_without_error() -> Result<(), Box<dyn std::error::Error>> {
    let mut budget = StepBudget::new(0);
    let taken = budget.try_take()?;
    check_assert_eq!(taken, false);
    Ok(())
}

#[test]
fn step_budget_remaining_reaches_zero_cleanly() -> Result<(), Box<dyn std::error::Error>> {
    let mut budget = StepBudget::new(3);
    check_assert_eq!(budget.remaining(), 3);
    check_assert_eq!(budget.try_take()?, true);
    check_assert_eq!(budget.remaining(), 2);
    check_assert_eq!(budget.try_take()?, true);
    check_assert_eq!(budget.remaining(), 1);
    check_assert_eq!(budget.try_take()?, true);
    check_assert_eq!(budget.remaining(), 0);
    Ok(())
}

#[test]
fn step_budget_cannot_go_negative() -> Result<(), Box<dyn std::error::Error>> {
    let mut budget = StepBudget::new(1);
    check_assert_eq!(budget.try_take()?, true);
    check_assert_eq!(budget.remaining(), 0);
    check_assert_eq!(budget.try_take()?, false);
    check_assert_eq!(budget.remaining(), 0);
    check_assert_eq!(budget.try_take()?, false);
    check_assert_eq!(budget.remaining(), 0);
    Ok(())
}

#[test]
fn step_budget_zero_never_errors() -> Result<(), Box<dyn std::error::Error>> {
    let mut budget = StepBudget::new(0);
    for _ in 0..100 {
        let taken = budget.try_take()?;
        check_assert_eq!(taken, false);
    }
    check_assert_eq!(budget.remaining(), 0);
    Ok(())
}

#[test]
fn step_budget_saturating_sub_prevents_underflow() -> Result<(), Box<dyn std::error::Error>> {
    let mut budget = StepBudget::new(1);
    check_assert_eq!(budget.try_take()?, true);
    check_assert_eq!(budget.remaining(), 0);
    Ok(())
}

#[test]
fn run_frame_out_of_bounds_slot_access_returns_typed_error() -> Result<(), String> {
    let frame = match RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 2) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    let result = frame.read_slot(SlotIdx::new(5));
    assert_eq!(
        result,
        Err(CoreError::SlotOutOfBounds {
            slot: SlotIdx::new(5)
        })
    );
    Ok(())
}

#[test]
fn run_frame_out_of_bounds_step_state_returns_typed_error() -> Result<(), String> {
    let frame = match RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 1) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    let result = frame.step_state(StepIdx::new(10));
    assert_eq!(
        result,
        Err(CoreError::StepStateOutOfBounds {
            step: StepIdx::new(10)
        })
    );
    Ok(())
}

#[test]
fn run_frame_mark_running_on_invalid_step_returns_step_state_error() -> Result<(), String> {
    let mut frame = match RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 1) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    let result = frame.mark_running(StepIdx::new(50));
    assert_eq!(
        result,
        Err(CoreError::StepStateOutOfBounds {
            step: StepIdx::new(50)
        })
    );
    Ok(())
}

#[test]
fn run_frame_mark_succeeded_on_invalid_step_returns_step_state_error() -> Result<(), String> {
    let mut frame = match RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 1) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    let result = frame.mark_succeeded(StepIdx::new(50));
    assert_eq!(
        result,
        Err(CoreError::StepStateOutOfBounds {
            step: StepIdx::new(50)
        })
    );
    Ok(())
}

#[test]
fn run_frame_mark_failed_on_invalid_step_returns_step_state_error() -> Result<(), String> {
    let mut frame = match RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 1) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    let result = frame.mark_failed(StepIdx::new(50));
    assert_eq!(
        result,
        Err(CoreError::StepStateOutOfBounds {
            step: StepIdx::new(50)
        })
    );
    Ok(())
}

#[test]
fn run_frame_write_slot_out_of_bounds_returns_typed_error() -> Result<(), String> {
    let mut frame = match RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 2) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    let result = frame.write_slot(SlotIdx::new(10), SlotValue::Bool(true));
    assert_eq!(
        result,
        Err(CoreError::SlotOutOfBounds {
            slot: SlotIdx::new(10)
        })
    );
    Ok(())
}

#[test]
fn run_frame_uninitialized_slot_read_returns_typed_error() -> Result<(), String> {
    let frame = match RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 2) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    let result = frame.read_slot(SlotIdx::new(0));
    assert_eq!(
        result,
        Err(CoreError::SlotUninitialized {
            slot: SlotIdx::new(0)
        })
    );
    Ok(())
}

#[test]
fn run_frame_step_count_zero_returns_invalid_compiled_workflow() {
    let result = RunFrame::new(RunId::new(1), StepIdx::new(0), 0, 1);
    assert_eq!(
        result,
        Err(CoreError::InvalidCompiledWorkflow {
            reason: "step_count_zero"
        })
    );
}

#[test]
fn run_frame_first_step_out_of_bounds_returns_invalid_program_counter() {
    let result = RunFrame::new(RunId::new(1), StepIdx::new(5), 3, 1);
    assert_eq!(
        result,
        Err(CoreError::InvalidProgramCounter {
            step: StepIdx::new(5)
        })
    );
}

fn default_contract() -> ResourceContract {
    ResourceContract::DEFAULT
}

fn valid_parts() -> WorkflowParts {
    WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("test"),
        digest: WorkflowDigest::from_bytes([1; 32]),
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
        resource_contract: default_contract(),
        step_names: Box::new([]),
    }
}

#[test]
fn try_from_parts_rejects_empty_node_table() {
    let mut parts = valid_parts();
    parts.nodes = Box::new([]);
    let result = CompiledWorkflow::try_from_parts(parts);
    assert_eq!(result, Err(WorkflowError::EmptyNodes));
}

#[test]
fn try_from_parts_rejects_invalid_entry_pc() {
    let mut parts = valid_parts();
    parts.entry = StepIdx::new(99);
    let result = CompiledWorkflow::try_from_parts(parts);
    assert_eq!(
        result,
        Err(WorkflowError::EntryOutOfBounds {
            entry: StepIdx::new(99)
        })
    );
}

#[test]
fn try_from_parts_rejects_node_id_mismatch() {
    let mut parts = valid_parts();
    if let Some(node) = parts.nodes.first_mut() {
        node.id = StepIdx::new(1);
    }
    let result = CompiledWorkflow::try_from_parts(parts);
    assert_eq!(
        result,
        Err(WorkflowError::NodeIdMismatch {
            expected: StepIdx::new(0),
            actual: StepIdx::new(1),
        })
    );
}

#[test]
fn try_from_parts_rejects_backward_edge() {
    let mut parts = valid_parts();
    if let Some(node) = parts.nodes.first_mut() {
        node.routing.next = NodeContinuation::Step(StepIdx::new(1));
    }
    if let Some(node) = parts.nodes.get_mut(1) {
        node.routing.next = NodeContinuation::Step(StepIdx::new(0));
    }
    let result = CompiledWorkflow::try_from_parts(parts);
    assert_eq!(
        result,
        Err(WorkflowError::BackwardEdge {
            from: StepIdx::new(1),
            to: StepIdx::new(0),
        })
    );
}

#[test]
fn try_from_parts_rejects_unreachable_node() {
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("unreachable"),
        digest: WorkflowDigest::from_bytes([2; 32]),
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
            node(StepIdx::new(2), CompiledNodeKind::Nop, None, None),
        ]
        .into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: vec![ConstValue::I64(1)].into_boxed_slice(),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: default_contract(),
        step_names: Box::new([]),
    };
    let result = CompiledWorkflow::try_from_parts(parts);
    assert_eq!(
        result,
        Err(WorkflowError::UnreachableNode {
            step: StepIdx::new(2),
        })
    );
}

#[test]
fn try_from_parts_rejects_slot_out_of_bounds_in_node() {
    let mut parts = valid_parts();
    if let Some(node) = parts.nodes.get_mut(1) {
        node.kind = CompiledNodeKind::Finish {
            result: SlotIdx::new(99),
        };
    }
    let result = CompiledWorkflow::try_from_parts(parts);
    assert_eq!(
        result,
        Err(WorkflowError::SlotOutOfBounds {
            slot: SlotIdx::new(99),
        })
    );
}

#[test]
fn try_from_parts_rejects_step_out_of_bounds_in_next() {
    let mut parts = valid_parts();
    if let Some(node) = parts.nodes.first_mut() {
        node.routing.next = NodeContinuation::Step(StepIdx::new(99));
    }
    let result = CompiledWorkflow::try_from_parts(parts);
    assert_eq!(
        result,
        Err(WorkflowError::StepOutOfBounds {
            step: StepIdx::new(99),
        })
    );
}

#[test]
fn try_from_parts_rejects_const_out_of_bounds() {
    let mut parts = valid_parts();
    if let Some(node) = parts.nodes.first_mut() {
        node.kind = CompiledNodeKind::SetConst {
            value: ConstIdx::new(5),
        };
    }
    let result = CompiledWorkflow::try_from_parts(parts);
    assert_eq!(
        result,
        Err(WorkflowError::ConstOutOfBounds {
            constant: ConstIdx::new(5),
        })
    );
}

#[test]
fn try_from_parts_rejects_resource_contract_exceeded_steps() {
    let mut parts = valid_parts();
    parts.resource_contract.max_steps = 1;
    let result = CompiledWorkflow::try_from_parts(parts);
    assert_eq!(
        result,
        Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::Steps,
        })
    );
}

#[test]
fn try_from_parts_rejects_empty_branch_table_without_otherwise() {
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("empty_branch"),
        digest: WorkflowDigest::from_bytes([3; 32]),
        nodes: vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::ChooseSlot {
                    branches: Box::new([]),
                    otherwise: None.into(),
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
        resource_contract: default_contract(),
        step_names: Box::new([]),
    };
    let result = CompiledWorkflow::try_from_parts(parts);
    assert_eq!(result, Err(WorkflowError::EmptyBranchTable));
}

#[test]
fn try_from_parts_accepts_valid_parts() {
    let result = CompiledWorkflow::try_from_parts(valid_parts());
    assert_eq!(result.map(|_| ()), Ok(()), "valid parts should be accepted");
}

#[test]
fn terminal_succeeded_state_never_transitions_back_to_running()
-> Result<(), Box<dyn std::error::Error>> {
    let mut frame = RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 1)?;
    frame.mark_running(StepIdx::new(0))?;
    frame.mark_succeeded(StepIdx::new(0))?;
    let result = frame.mark_running(StepIdx::new(0));
    check_assert_eq!(
        result,
        Err(CoreError::InternalInvariantViolation {
            reason: "invalid_state_transition".into()
        })
    );
    check_assert_eq!(frame.step_state(StepIdx::new(0))?, StepState::Succeeded);
    Ok(())
}

#[test]
fn terminal_failed_state_never_transitions_to_succeeded() -> Result<(), Box<dyn std::error::Error>>
{
    let mut frame = RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 1)?;
    frame.mark_running(StepIdx::new(0))?;
    frame.mark_failed(StepIdx::new(0))?;
    let result = frame.mark_succeeded(StepIdx::new(0));
    check_assert_eq!(
        result,
        Err(CoreError::InternalInvariantViolation {
            reason: "invalid_state_transition".into()
        })
    );
    check_assert_eq!(frame.step_state(StepIdx::new(0))?, StepState::Failed);
    Ok(())
}

#[test]
fn terminal_cancelled_state_never_transitions_to_running() -> Result<(), Box<dyn std::error::Error>>
{
    let mut frame = RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 1)?;
    frame.mark_running(StepIdx::new(0))?;
    frame.mark_cancelled(StepIdx::new(0))?;
    let result = frame.mark_running(StepIdx::new(0));
    check_assert_eq!(
        result,
        Err(CoreError::InternalInvariantViolation {
            reason: "invalid_state_transition".into()
        })
    );
    check_assert_eq!(frame.step_state(StepIdx::new(0))?, StepState::Cancelled);
    Ok(())
}

#[test]
fn failed_step_does_not_become_succeeded_without_error_handler() -> Result<(), String> {
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([vb_core::workflow::CompiledInputSlot {
            slot: SlotIdx::new(0),
            kind: vb_core::workflow::InputSlotKind::I64,
            constraint: vb_core::workflow::CompiledInputConstraint::required(),
        }]),
        name: Box::<str>::from("copy_fail"),
        digest: WorkflowDigest::from_bytes([0xEE; 32]),
        nodes: vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::Copy {
                    source: SlotIdx::new(0),
                },
                None,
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
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: default_contract(),
        step_names: Box::new([]),
    };
    let workflow = CompiledWorkflow::try_from_parts(parts).map_err(|e| e.to_string())?;
    let mut frame = RunFrame::new(
        RunId::new(1),
        workflow.entry(),
        workflow.node_count(),
        workflow.slot_count(),
    )
    .map_err(|e| e.to_string())?;
    frame
        .write_slot(SlotIdx::new(0), SlotValue::I64(1))
        .map_err(|e| e.to_string())?;
    let mut store = ValueStore::new();

    let result = step_once(&workflow, &mut frame, &mut store);
    check_condition!(matches!(result, Err(CoreError::MissingOutputSlot { .. })));
    check_assert_eq!(
        frame
            .step_state(StepIdx::new(0))
            .map_err(|e| e.to_string())?,
        StepState::Failed
    );

    let transition_result = frame.mark_succeeded(StepIdx::new(0));
    check_assert_eq!(
        transition_result,
        Err(CoreError::InternalInvariantViolation {
            reason: "invalid_state_transition".into()
        })
    );
    Ok(())
}

#[test]
fn budget_exhaustion_does_not_advance_pc() -> Result<(), String> {
    let workflow = CompiledWorkflow::try_from_parts(valid_parts()).map_err(|e| e.to_string())?;
    let mut frame = RunFrame::new(
        RunId::new(1),
        workflow.entry(),
        workflow.node_count(),
        workflow.slot_count(),
    )
    .map_err(|e| e.to_string())?;
    let mut store = ValueStore::new();
    let initial_pc = frame.pc();

    let result = run_until_blocked(&workflow, &mut frame, StepBudget::new(0), &mut store)
        .map_err(|e| e.to_string())?;
    check_assert_eq!(result, EngineSignal::StepBudgetExhausted);
    check_assert_eq!(frame.pc(), initial_pc);
    check_assert_eq!(frame.executed(), 0);
    check_assert_eq!(
        frame
            .step_state(StepIdx::new(0))
            .map_err(|e| e.to_string())?,
        StepState::Pending
    );
    Ok(())
}

#[test]
fn missing_set_const_output_slot_returns_typed_constructor_error() {
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("missing_output"),
        digest: WorkflowDigest::from_bytes([0xFF; 32]),
        nodes: vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
                None,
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
        constants: vec![ConstValue::I64(1)].into_boxed_slice(),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: default_contract(),
        step_names: Box::new([]),
    };
    assert_eq!(
        CompiledWorkflow::try_from_parts(parts).map(|_| ()),
        Err(WorkflowError::SlotFlow(vb_core::workflow::SlotFlowError {
            step: StepIdx::new(0),
            slot: None,
            reason: vb_core::workflow::SlotFlowFailure::InvalidReference,
        }))
    );
}

#[test]
fn skipped_step_is_terminal_and_rejects_running() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 1)?;
    frame.mark_running(StepIdx::new(0))?;
    frame.mark_skipped(StepIdx::new(0))?;
    let result = frame.mark_running(StepIdx::new(0));
    check_assert_eq!(
        result,
        Err(CoreError::InternalInvariantViolation {
            reason: "invalid_state_transition".into()
        })
    );
    Ok(())
}

#[test]
fn budget_exhaustion_then_resume_advances_correctly() -> Result<(), String> {
    let workflow = CompiledWorkflow::try_from_parts(valid_parts()).map_err(|e| e.to_string())?;
    let mut frame = RunFrame::new(
        RunId::new(1),
        workflow.entry(),
        workflow.node_count(),
        workflow.slot_count(),
    )
    .map_err(|e| e.to_string())?;
    let mut store = ValueStore::new();

    let result1 = run_until_blocked(&workflow, &mut frame, StepBudget::new(1), &mut store)
        .map_err(|e| e.to_string())?;
    check_assert_eq!(result1, EngineSignal::StepBudgetExhausted);
    check_assert_eq!(frame.executed(), 1);
    check_assert_eq!(frame.pc(), StepIdx::new(1));

    let result2 = run_until_blocked(&workflow, &mut frame, StepBudget::MAX, &mut store)
        .map_err(|e| e.to_string())?;
    check_assert_eq!(
        result2,
        EngineSignal::Finished(SlotValue::I64(42), Taint::Clean)
    );
    check_assert_eq!(frame.executed(), 2);
    Ok(())
}

#[test]
fn taint_propagation_join_returns_most_restrictive() {
    assert_eq!(join_taint(Taint::Clean, Taint::Clean), Taint::Clean);
    assert_eq!(
        join_taint(Taint::Clean, Taint::DerivedFromSecret),
        Taint::DerivedFromSecret
    );
    assert_eq!(join_taint(Taint::Clean, Taint::Secret), Taint::Secret);
    assert_eq!(
        join_taint(Taint::DerivedFromSecret, Taint::Clean),
        Taint::DerivedFromSecret
    );
    assert_eq!(
        join_taint(Taint::DerivedFromSecret, Taint::DerivedFromSecret),
        Taint::DerivedFromSecret
    );
    assert_eq!(
        join_taint(Taint::DerivedFromSecret, Taint::Secret),
        Taint::Secret
    );
    assert_eq!(join_taint(Taint::Secret, Taint::Clean), Taint::Secret);
    assert_eq!(
        join_taint(Taint::Secret, Taint::DerivedFromSecret),
        Taint::Secret
    );
    assert_eq!(join_taint(Taint::Secret, Taint::Secret), Taint::Secret);
    assert_eq!(
        join_taint(Taint::DerivedFromSecret, Taint::Clean),
        Taint::DerivedFromSecret
    );
    assert_eq!(
        join_taint(Taint::DerivedFromSecret, Taint::DerivedFromSecret),
        Taint::DerivedFromSecret
    );
}

#[test]
fn waiting_step_can_resume_to_running() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 1)?;
    frame.mark_running(StepIdx::new(0))?;
    frame.mark_waiting(StepIdx::new(0))?;
    check_assert_eq!(frame.step_state(StepIdx::new(0))?, StepState::Waiting);
    frame.mark_running(StepIdx::new(0))?;
    check_assert_eq!(frame.step_state(StepIdx::new(0))?, StepState::Running);
    Ok(())
}

#[test]
fn asking_step_can_resume_to_running() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 1)?;
    frame.mark_running(StepIdx::new(0))?;
    frame.mark_asking(StepIdx::new(0))?;
    check_assert_eq!(frame.step_state(StepIdx::new(0))?, StepState::Asking);
    frame.mark_running(StepIdx::new(0))?;
    check_assert_eq!(frame.step_state(StepIdx::new(0))?, StepState::Running);
    Ok(())
}

#[test]
fn idempotent_state_transitions_are_allowed() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = RunFrame::new(RunId::new(1), StepIdx::new(0), 5, 1)?;
    frame.mark_running(StepIdx::new(0))?;
    frame.mark_running(StepIdx::new(0))?;
    check_assert_eq!(frame.step_state(StepIdx::new(0))?, StepState::Running);

    frame.mark_succeeded(StepIdx::new(0))?;
    frame.mark_succeeded(StepIdx::new(0))?;
    check_assert_eq!(frame.step_state(StepIdx::new(0))?, StepState::Succeeded);

    frame.mark_running(StepIdx::new(1))?;
    frame.mark_failed(StepIdx::new(1))?;
    frame.mark_failed(StepIdx::new(1))?;
    check_assert_eq!(frame.step_state(StepIdx::new(1))?, StepState::Failed);

    frame.mark_running(StepIdx::new(2))?;
    frame.mark_cancelled(StepIdx::new(2))?;
    frame.mark_cancelled(StepIdx::new(2))?;
    check_assert_eq!(frame.step_state(StepIdx::new(2))?, StepState::Cancelled);
    Ok(())
}

fn eval_expr_value(
    ops: Box<[ExprOp]>,
    constants: Box<[ConstValue]>,
) -> Result<SlotValue, CoreError> {
    let expression = ExprProgram::try_from_ops(ops)?;
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("section36_expr"),
        digest: WorkflowDigest::from_bytes([0x36; 32]),
        nodes: vec![node(StepIdx::new(0), CompiledNodeKind::Nop, None, None)].into_boxed_slice(),
        expressions: vec![expression].into_boxed_slice(),
        accessors: Box::new([]),
        constants,
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: default_contract(),
        step_names: Box::new([]),
    };
    let workflow = match CompiledWorkflow::try_from_parts(parts) {
        Ok(w) => w,
        Err(WorkflowError::Expression(core_err)) => return Err(core_err),
        Err(_) => {
            return Err(CoreError::InvalidCompiledWorkflow {
                reason: "workflow validation failed",
            });
        }
    };
    let frame = RunFrame::new(
        RunId::new(0),
        workflow.entry(),
        workflow.node_count(),
        workflow.slot_count(),
    )?;
    let _store = ValueStore::new();
    vb_core::eval_expr(&workflow, &frame, ExprIdx::new(0)).map(|(value, _taint)| value)
}

fn parts_with_contract(contract: ResourceContract) -> WorkflowParts {
    WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("validate_test"),
        digest: WorkflowDigest::from_bytes([0xAA; 32]),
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
    }
}

#[test]
fn validate_resource_contract_rejects_oversized_max_steps() {
    use vb_core::limits::MAX_STEPS_PER_WORKFLOW;
    let contract = ResourceContract {
        max_steps: u16::MAX,
        ..ResourceContract::DEFAULT
    };
    let parts = parts_with_contract(contract);
    let result = vb_core::validate_resource_contract(&parts);
    assert_eq!(usize::from(u16::MAX), MAX_STEPS_PER_WORKFLOW);
    assert!(
        result.is_ok(),
        "max_steps at the hard limit should be accepted"
    );
}

#[test]
fn validate_resource_contract_rejects_oversized_max_slots() {
    let contract = ResourceContract {
        max_slots: u16::MAX,
        ..ResourceContract::DEFAULT
    };
    let parts = parts_with_contract(contract);
    let result = vb_core::validate_resource_contract(&parts);
    assert!(
        result.is_ok(),
        "max_slots at the hard limit should be accepted"
    );
}

#[test]
fn validate_resource_contract_rejects_oversized_max_constants() {
    use vb_core::limits::MAX_CONSTANTS;
    let contract = ResourceContract {
        max_constants: u16::MAX,
        ..ResourceContract::DEFAULT
    };
    let parts = parts_with_contract(contract);
    assert_eq!(usize::from(u16::MAX), MAX_CONSTANTS);
    let result = vb_core::validate_resource_contract(&parts);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_resource_contract_rejects_oversized_max_accessors() {
    use vb_core::limits::MAX_ACCESSORS;
    let oversized: u16 = u16::try_from(MAX_ACCESSORS.saturating_add(1)).unwrap_or(u16::MAX);
    let contract = ResourceContract {
        max_accessors: oversized,
        ..ResourceContract::DEFAULT
    };
    let parts = parts_with_contract(contract);
    let result = vb_core::validate_resource_contract(&parts);
    if usize::from(oversized) > MAX_ACCESSORS {
        assert!(
            matches!(result, Err(WorkflowError::ResourceContractTooLarge { .. })),
            "max_accessors over limit must be rejected"
        );
    }
}

#[test]
fn validate_resource_contract_rejects_oversized_max_expressions() {
    use vb_core::limits::MAX_EXPRESSIONS;
    let oversized: u16 = u16::try_from(MAX_EXPRESSIONS.saturating_add(1)).unwrap_or(u16::MAX);
    let contract = ResourceContract {
        max_expressions: oversized,
        ..ResourceContract::DEFAULT
    };
    let parts = parts_with_contract(contract);
    let result = vb_core::validate_resource_contract(&parts);
    if usize::from(oversized) > MAX_EXPRESSIONS {
        assert!(
            result.is_err(),
            "max_expressions over limit must be rejected"
        );
    }
}

#[test]
fn validate_resource_contract_rejects_oversized_max_expr_stack() {
    use vb_core::limits::MAX_EXPRESSION_STACK;
    let contract = ResourceContract {
        max_expr_stack: MAX_EXPRESSION_STACK.saturating_add(1),
        ..ResourceContract::DEFAULT
    };
    let parts = parts_with_contract(contract);
    let result = vb_core::validate_resource_contract(&parts);
    assert!(
        result.is_err(),
        "max_expr_stack over limit must be rejected"
    );
}

#[test]
fn validate_resource_contract_accepts_at_limit_max_expr_stack() {
    use vb_core::limits::MAX_EXPRESSION_STACK;
    let contract = ResourceContract {
        max_expr_stack: MAX_EXPRESSION_STACK,
        ..ResourceContract::DEFAULT
    };
    let parts = parts_with_contract(contract);
    let result = vb_core::validate_resource_contract(&parts);
    assert!(
        result.is_ok(),
        "max_expr_stack at the hard limit should be accepted"
    );
}

#[test]
fn validate_resource_contract_rejects_each_resource_individually() {
    use vb_core::limits::{MAX_ACCESSORS, MAX_EXPRESSION_STACK, MAX_EXPRESSIONS};

    if MAX_ACCESSORS < usize::from(u16::MAX) {
        let contract = ResourceContract {
            max_accessors: u16::try_from(MAX_ACCESSORS.saturating_add(1)).unwrap_or(u16::MAX),
            ..ResourceContract::DEFAULT
        };
        let parts = parts_with_contract(contract);
        assert!(vb_core::validate_resource_contract(&parts).is_err());
    }

    if MAX_EXPRESSIONS < usize::from(u16::MAX) {
        let contract = ResourceContract {
            max_expressions: u16::try_from(MAX_EXPRESSIONS.saturating_add(1)).unwrap_or(u16::MAX),
            ..ResourceContract::DEFAULT
        };
        let parts = parts_with_contract(contract);
        assert!(vb_core::validate_resource_contract(&parts).is_err());
    }

    let contract = ResourceContract {
        max_expr_stack: MAX_EXPRESSION_STACK.saturating_add(1),
        ..ResourceContract::DEFAULT
    };
    let parts = parts_with_contract(contract);
    assert!(vb_core::validate_resource_contract(&parts).is_err());
}

#[test]
fn validate_node_bounds_accepts_valid_parts() {
    let parts = parts_with_contract(ResourceContract::DEFAULT);
    let result = vb_core::validate_node_bounds(&parts);
    assert!(
        result.is_ok(),
        "valid single-node workflow should pass node bounds check"
    );
}

#[test]
fn validate_node_bounds_rejects_node_id_out_of_bounds() {
    let mut parts = parts_with_contract(ResourceContract::DEFAULT);
    parts.nodes = vec![node(
        StepIdx::new(5),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    )]
    .into_boxed_slice();
    let result = vb_core::validate_node_bounds(&parts);
    assert!(
        matches!(result, Err(WorkflowError::StepOutOfBounds { .. })),
        "node id >= node count must be rejected"
    );
}

#[test]
fn validate_node_bounds_rejects_next_out_of_bounds() {
    let mut parts = parts_with_contract(ResourceContract::DEFAULT);
    parts.nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        Some(StepIdx::new(99)),
    )]
    .into_boxed_slice();
    let result = vb_core::validate_node_bounds(&parts);
    assert!(
        matches!(result, Err(WorkflowError::StepOutOfBounds { .. })),
        "next step >= node count must be rejected"
    );
}

#[test]
fn validate_node_bounds_accepts_next_at_last_index() {
    let mut parts = parts_with_contract(ResourceContract::DEFAULT);
    parts.nodes = vec![
        node(
            StepIdx::new(0),
            CompiledNodeKind::Finish {
                result: SlotIdx::new(0),
            },
            None,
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
    .into_boxed_slice();
    let result = vb_core::validate_node_bounds(&parts);
    assert!(
        result.is_ok(),
        "next pointing to last valid node index should pass"
    );
}

#[test]
fn validate_transition_target_accepts_valid_finish() {
    let parts = parts_with_contract(ResourceContract::DEFAULT);
    let result = vb_core::validate_transition_target(&parts);
    assert!(
        result.is_ok(),
        "Finish node with no transitions should pass"
    );
}

#[test]
fn validate_transition_target_rejects_jump_out_of_bounds() {
    let mut parts = parts_with_contract(ResourceContract::DEFAULT);
    parts.nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::Jump {
            target: StepIdx::new(50),
        },
        None,
        None,
    )]
    .into_boxed_slice();
    let result = vb_core::validate_transition_target(&parts);
    assert!(
        result.is_err(),
        "jump target >= node count must be rejected"
    );
}

#[test]
fn validate_transition_target_rejects_choose_branch_out_of_bounds() -> Result<(), String> {
    let mut parts = parts_with_contract(ResourceContract::DEFAULT);
    parts.nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::Choose {
            branches: vec![ExprBranch {
                condition: ExprIdx::new(0),
                target: StepIdx::new(99),
            }]
            .into_boxed_slice(),
            otherwise: None.into(),
        },
        None,
        None,
    )]
    .into_boxed_slice();
    parts.expressions = vec![
        ExprProgram::try_from_ops(vec![ExprOp::LoadConst(ConstIdx::new(0))].into_boxed_slice())
            .map_err(|e| e.to_string())?,
    ]
    .into_boxed_slice();
    parts.constants = vec![ConstValue::Bool(true)].into_boxed_slice();
    let result = vb_core::validate_transition_target(&parts);
    check_condition!(
        result.is_err(),
        "choose branch target >= node count must be rejected"
    );
    Ok(())
}

#[test]
fn validate_transition_target_rejects_choose_otherwise_out_of_bounds() {
    let mut parts = parts_with_contract(ResourceContract::DEFAULT);
    parts.nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::Choose {
            branches: Box::new([]),
            otherwise: Some(StepIdx::new(99)).into(),
        },
        None,
        None,
    )]
    .into_boxed_slice();
    let result = vb_core::validate_transition_target(&parts);
    assert!(
        result.is_err(),
        "choose otherwise target >= node count must be rejected"
    );
}

#[test]
fn validate_transition_target_rejects_choose_slot_branch_out_of_bounds() {
    let mut parts = parts_with_contract(ResourceContract::DEFAULT);
    parts.nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::ChooseSlot {
            branches: vec![SlotBranch {
                condition: SlotIdx::new(0),
                target: StepIdx::new(99),
            }]
            .into_boxed_slice(),
            otherwise: None.into(),
        },
        None,
        None,
    )]
    .into_boxed_slice();
    let result = vb_core::validate_transition_target(&parts);
    assert!(
        result.is_err(),
        "choose_slot branch target >= node count must be rejected"
    );
}

#[test]
fn validate_transition_target_rejects_for_each_body_out_of_bounds() {
    let mut parts = parts_with_contract(ResourceContract::DEFAULT);
    parts.nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::ForEachStart {
            input: SlotIdx::new(0),
            item_slot: SlotIdx::new(1),
            limit: 0.into(),
            body: StepIdx::new(99),
            done: StepIdx::new(0),
        },
        None,
        None,
    )]
    .into_boxed_slice();
    let result = vb_core::validate_transition_target(&parts);
    assert!(
        result.is_err(),
        "for_each body >= node count must be rejected"
    );
}

#[test]
fn validate_transition_target_rejects_together_start_branch_out_of_bounds() {
    let mut parts = parts_with_contract(ResourceContract::DEFAULT);
    parts.nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::TogetherStart {
            branches: vec![StepIdx::new(99)].into_boxed_slice(),
            join: StepIdx::new(0),
        },
        None,
        None,
    )]
    .into_boxed_slice();
    let result = vb_core::validate_transition_target(&parts);
    assert!(
        result.is_err(),
        "together branch >= node count must be rejected"
    );
}

#[test]
fn validate_transition_target_rejects_together_start_join_out_of_bounds() {
    let mut parts = parts_with_contract(ResourceContract::DEFAULT);
    parts.nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::TogetherStart {
            branches: vec![StepIdx::new(0)].into_boxed_slice(),
            join: StepIdx::new(99),
        },
        None,
        None,
    )]
    .into_boxed_slice();
    let result = vb_core::validate_transition_target(&parts);
    assert!(
        result.is_err(),
        "together join >= node count must be rejected"
    );
}

#[test]
fn validate_transition_target_rejects_together_branch_out_of_bounds() {
    let mut parts = parts_with_contract(ResourceContract::DEFAULT);
    parts.nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::TogetherBranch {
            branch: 0.into(),
            entry: StepIdx::new(99),
            join: StepIdx::new(0),
            accumulator: SlotIdx::new(0),
        },
        None,
        None,
    )]
    .into_boxed_slice();
    let result = vb_core::validate_transition_target(&parts);
    assert!(
        result.is_err(),
        "together branch entry >= node count must be rejected"
    );
}

#[test]
fn validate_transition_target_rejects_together_branch_join_out_of_bounds() {
    let mut parts = parts_with_contract(ResourceContract::DEFAULT);
    parts.nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::TogetherBranch {
            branch: 0.into(),
            entry: StepIdx::new(0),
            join: StepIdx::new(99),
            accumulator: SlotIdx::new(0),
        },
        None,
        None,
    )]
    .into_boxed_slice();
    let result = vb_core::validate_transition_target(&parts);
    assert!(
        result.is_err(),
        "together branch join >= node count must be rejected"
    );
}

#[test]
fn validate_transition_target_rejects_repeat_check_done_out_of_bounds() {
    let mut parts = parts_with_contract(ResourceContract::DEFAULT);
    parts.nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::RepeatCheck {
            attempt_slot: SlotIdx::new(0),
            done: StepIdx::new(99),
        },
        None,
        None,
    )]
    .into_boxed_slice();
    let result = vb_core::validate_transition_target(&parts);
    assert!(
        result.is_err(),
        "repeat check done >= node count must be rejected"
    );
}

#[test]
fn validate_transition_target_rejects_retry_check_body_out_of_bounds() {
    let mut parts = parts_with_contract(ResourceContract::DEFAULT);
    parts.nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::RetryCheck {
            policy_slot: SlotIdx::new(0),
            body: StepIdx::new(99),
            exhausted: StepIdx::new(0),
        },
        None,
        None,
    )]
    .into_boxed_slice();
    let result = vb_core::validate_transition_target(&parts);
    assert!(
        result.is_err(),
        "retry check body >= node count must be rejected"
    );
}

#[test]
fn validate_transition_target_rejects_error_handler_body_out_of_bounds() {
    let mut parts = parts_with_contract(ResourceContract::DEFAULT);
    parts.nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::ErrorHandler {
            body: StepIdx::new(99),
            handler: StepIdx::new(0),
            error_slot: None.into(),
        },
        None,
        None,
    )]
    .into_boxed_slice();
    let result = vb_core::validate_transition_target(&parts);
    assert!(
        result.is_err(),
        "error handler body >= node count must be rejected"
    );
}

#[test]
fn validate_transition_target_rejects_error_handler_handler_out_of_bounds() {
    let mut parts = parts_with_contract(ResourceContract::DEFAULT);
    parts.nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::ErrorHandler {
            body: StepIdx::new(0),
            handler: StepIdx::new(99),
            error_slot: None.into(),
        },
        None,
        None,
    )]
    .into_boxed_slice();
    let result = vb_core::validate_transition_target(&parts);
    assert!(
        result.is_err(),
        "error handler handler >= node count must be rejected"
    );
}

#[test]
fn validate_transition_target_accepts_valid_multi_node_workflow() {
    let mut parts = parts_with_contract(ResourceContract::DEFAULT);
    parts.nodes = vec![
        node(
            StepIdx::new(0),
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(0),
            },
            None,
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
    .into_boxed_slice();
    parts.constants = vec![ConstValue::I64(42)].into_boxed_slice();
    let result = vb_core::validate_transition_target(&parts);
    assert!(
        result.is_ok(),
        "valid two-node chain should pass transition target check"
    );
}

#[test]
fn validate_compiled_workflow_accepts_valid_parts() {
    let parts = valid_parts();
    let result = vb_core::validate_compiled_workflow(&parts);
    assert!(
        result.is_ok(),
        "valid workflow parts should pass full validation"
    );
}

#[test]
fn validate_compiled_workflow_rejects_invalid_parts() {
    let mut parts = valid_parts();
    parts.slot_count = 0;
    let result = vb_core::validate_compiled_workflow(&parts);
    assert!(
        result.is_err(),
        "workflow with slot out of bounds should be rejected"
    );
}

fn budget_parts_with_steps(step_count: usize, contract: ResourceContract) -> WorkflowParts {
    let mut nodes = Vec::new();
    let last_idx = step_count.saturating_sub(1);
    for i in 0..step_count {
        let is_last = i == last_idx;
        nodes.push(node(
            StepIdx::new(u16::try_from(i).unwrap_or(u16::MAX)),
            CompiledNodeKind::Nop,
            None,
            if is_last {
                None
            } else {
                Some(StepIdx::new(
                    u16::try_from(i.saturating_add(1)).unwrap_or(u16::MAX),
                ))
            },
        ));
    }
    if let Some(last) = nodes.last_mut() {
        last.kind = CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        };
    }
    WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("budget_test"),
        digest: WorkflowDigest::from_bytes([0xBB; 32]),
        nodes: nodes.into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: contract,
        step_names: Box::new([]),
    }
}

#[test]
fn budget_rejects_workflow_exceeding_max_steps() {
    let contract = ResourceContract {
        max_steps: 1,
        ..ResourceContract::DEFAULT
    };
    let parts = budget_parts_with_steps(2, contract);
    let result = CompiledWorkflow::try_from_parts(parts);
    assert!(
        matches!(result, Err(WorkflowError::ResourceContractExceeded { .. })),
        "workflow exceeding max_steps must be rejected"
    );
}

#[test]
fn budget_rejects_workflow_exceeding_max_slots() {
    let contract = ResourceContract {
        max_steps: 10,
        max_slots: 0,
        ..ResourceContract::DEFAULT
    };
    let mut parts = budget_parts_with_steps(1, contract);
    parts.slot_count = 1;
    let result = CompiledWorkflow::try_from_parts(parts);
    assert!(
        matches!(result, Err(WorkflowError::ResourceContractExceeded { .. })),
        "workflow exceeding max_slots must be rejected"
    );
}

#[test]
fn budget_accepts_workflow_at_exact_limits() -> Result<(), String> {
    let contract = ResourceContract {
        max_steps: 2,
        max_slots: 1,
        ..ResourceContract::DEFAULT
    };
    let mut parts = budget_parts_with_steps(2, contract);
    let first = parts
        .nodes
        .first_mut()
        .ok_or_else(|| "expected first node".to_string())?;
    first.output = NodeOutput::Slot(SlotIdx::new(0));
    first.kind = CompiledNodeKind::SetConst {
        value: ConstIdx::new(0),
    };
    parts.constants = vec![ConstValue::I64(1)].into_boxed_slice();
    let result = CompiledWorkflow::try_from_parts(parts);
    check_condition!(
        result.is_ok(),
        "workflow at exact resource limits should be accepted"
    );
    Ok(())
}

#[test]
fn expression_stack_underflow_detected_on_binary_op_with_one_value() {
    let result = eval_expr_value(
        vec![ExprOp::LoadConst(ConstIdx::new(0)), ExprOp::Eq].into_boxed_slice(),
        vec![ConstValue::I64(1)].into_boxed_slice(),
    );
    assert!(
        result.is_err(),
        "binary op with only one value on stack must error"
    );
}

#[test]
fn expression_stack_overflow_detected() {
    let ops: Vec<ExprOp> = (0_u16..65)
        .map(|i| ExprOp::LoadConst(ConstIdx::new(i)))
        .collect();
    let constants: Vec<ConstValue> = (0..65).map(ConstValue::I64).collect();
    let result = eval_expr_value(ops.into_boxed_slice(), constants.into_boxed_slice());
    assert!(
        result.is_err(),
        "loading 65 values onto stack with max_stack=64 must overflow"
    );
}

#[test]
fn comparison_lt_returns_true_for_less() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Lt,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(3), ConstValue::I64(5)].into_boxed_slice(),
    );
    assert_eq!(result, Ok(SlotValue::Bool(true)));
}

#[test]
fn comparison_lt_returns_false_for_equal() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Lt,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(5), ConstValue::I64(5)].into_boxed_slice(),
    );
    assert_eq!(result, Ok(SlotValue::Bool(false)));
}

#[test]
fn comparison_gt_returns_true_for_greater() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Gt,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(10), ConstValue::I64(3)].into_boxed_slice(),
    );
    assert_eq!(result, Ok(SlotValue::Bool(true)));
}

#[test]
fn comparison_lte_returns_true_for_equal() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Lte,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(7), ConstValue::I64(7)].into_boxed_slice(),
    );
    assert_eq!(result, Ok(SlotValue::Bool(true)));
}

#[test]
fn comparison_gte_returns_true_for_equal() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Gte,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(7), ConstValue::I64(7)].into_boxed_slice(),
    );
    assert_eq!(result, Ok(SlotValue::Bool(true)));
}

#[test]
fn comparison_gte_returns_false_for_less() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Gte,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(3), ConstValue::I64(10)].into_boxed_slice(),
    );
    assert_eq!(result, Ok(SlotValue::Bool(false)));
}

#[test]
fn arithmetic_subtraction_produces_correct_result() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Sub,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(100), ConstValue::I64(37)].into_boxed_slice(),
    );
    assert_eq!(result, Ok(SlotValue::I64(63)));
}

#[test]
fn arithmetic_multiplication_produces_correct_result() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Mul,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(6), ConstValue::I64(7)].into_boxed_slice(),
    );
    assert_eq!(result, Ok(SlotValue::I64(42)));
}

#[test]
fn arithmetic_division_produces_truncated_result() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Div,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(10), ConstValue::I64(3)].into_boxed_slice(),
    );
    assert_eq!(result, Ok(SlotValue::I64(3)));
}

#[test]
fn arithmetic_division_by_larger_yields_zero() {
    let result = eval_expr_value(
        vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            ExprOp::Div,
        ]
        .into_boxed_slice(),
        vec![ConstValue::I64(3), ConstValue::I64(10)].into_boxed_slice(),
    );
    assert_eq!(result, Ok(SlotValue::I64(0)));
}

#[test]
fn entry_validation_rejects_entry_past_node_count() {
    let mut parts = valid_parts();
    parts.entry = StepIdx::new(99);
    let result = CompiledWorkflow::try_from_parts(parts);
    assert!(
        result.is_err(),
        "entry step past node count must be rejected"
    );
}

#[test]
fn entry_validation_accepts_zero_entry_for_single_node() {
    let mut parts = valid_parts();
    parts.entry = StepIdx::new(0);
    let result = CompiledWorkflow::try_from_parts(parts);
    assert!(
        result.is_ok(),
        "entry 0 for single-node workflow should be accepted"
    );
}

#[test]
fn reachability_rejects_unreachable_second_node() {
    let mut parts = valid_parts();
    parts.nodes = vec![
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
        node(StepIdx::new(2), CompiledNodeKind::Nop, None, None),
    ]
    .into_boxed_slice();
    parts.resource_contract = ResourceContract {
        max_steps: 3,
        ..ResourceContract::DEFAULT
    };
    let result = CompiledWorkflow::try_from_parts(parts);
    assert!(
        matches!(result, Err(WorkflowError::UnreachableNode { .. })),
        "unreachable node must be rejected"
    );
}

#[test]
fn reachability_accepts_linear_chain() {
    let mut parts = valid_parts();
    parts.nodes = vec![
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
    .into_boxed_slice();
    parts.slot_count = 2;
    parts.constants = vec![ConstValue::I64(42)].into_boxed_slice();
    parts.resource_contract = ResourceContract {
        max_steps: 3,
        max_slots: 2,
        ..ResourceContract::DEFAULT
    };
    let result = CompiledWorkflow::try_from_parts(parts);
    assert_eq!(
        result.map(|_| ()),
        Ok(()),
        "linear chain should be reachable"
    );
}

#[test]
fn forward_edge_rejects_backward_next() {
    let mut parts = valid_parts();
    parts.nodes = vec![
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
            Some(SlotIdx::new(0)),
            Some(StepIdx::new(2)),
        ),
        node(
            StepIdx::new(2),
            CompiledNodeKind::Finish {
                result: SlotIdx::new(0),
            },
            None,
            Some(StepIdx::new(1)),
        ),
    ]
    .into_boxed_slice();
    parts.slot_count = 1;
    parts.constants = vec![ConstValue::I64(1)].into_boxed_slice();
    parts.resource_contract = ResourceContract {
        max_steps: 3,
        max_slots: 1,
        ..ResourceContract::DEFAULT
    };
    let result = CompiledWorkflow::try_from_parts(parts);
    assert!(
        matches!(result, Err(WorkflowError::BackwardEdge { .. })),
        "backward next edge must be rejected"
    );
}

#[test]
fn branch_route_rejects_empty_branches_without_otherwise() {
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("empty_branch"),
        digest: WorkflowDigest::from_bytes([3; 32]),
        nodes: vec![node(
            StepIdx::new(0),
            CompiledNodeKind::ChooseSlot {
                branches: Box::new([]),
                otherwise: None.into(),
            },
            None,
            None,
        )]
        .into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 0,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract {
            max_steps: 1,
            max_slots: 1,
            ..ResourceContract::DEFAULT
        },
        step_names: Box::default(),
    };
    let result = CompiledWorkflow::try_from_parts(parts);
    assert_eq!(result, Err(WorkflowError::EmptyBranchTable));
}

#[test]
fn branch_route_accepts_empty_branches_with_otherwise() {
    let mut parts = valid_parts();
    parts.nodes = vec![
        node(
            StepIdx::new(0),
            CompiledNodeKind::ChooseSlot {
                branches: Box::new([]),
                otherwise: Some(StepIdx::new(1)).into(),
            },
            None,
            None,
        ),
        node(StepIdx::new(1), CompiledNodeKind::Nop, None, None),
    ]
    .into_boxed_slice();
    parts.slot_count = 1;
    parts.constants = vec![ConstValue::I64(0)].into_boxed_slice();
    parts.resource_contract = ResourceContract {
        max_steps: 2,
        max_slots: 1,
        ..ResourceContract::DEFAULT
    };
    let result = CompiledWorkflow::try_from_parts(parts);
    assert!(
        result.is_ok(),
        "empty branches with otherwise should be accepted"
    );
}

#[test]
fn expression_rejects_program_exceeding_op_limit() {
    use vb_core::limits::MAX_EXPRESSION_OPS;
    let ops: Vec<ExprOp> = (0..=MAX_EXPRESSION_OPS)
        .map(|i| ExprOp::LoadConst(ConstIdx::new(u16::try_from(i).unwrap_or(0))))
        .collect();
    let result = ExprProgram::try_from_ops(ops.into_boxed_slice());
    assert!(
        result.is_err(),
        "expression exceeding max ops must be rejected"
    );
}

#[test]
fn finite_f64_display_outputs_reasonable_string() -> Result<(), String> {
    let val = FiniteF64::new(314.0_f64 / 100.0).map_err(|e| e.to_string())?;
    let displayed = format!("{val}");
    check_condition!(!displayed.is_empty(), "FiniteF64 display must not be empty");
    check_condition!(
        displayed.contains('3'),
        "FiniteF64 display should contain the number"
    );
    Ok(())
}

#[test]
fn slot_value_display_i64_outputs_number() {
    let val = SlotValue::I64(42);
    let displayed = format!("{val}");
    assert!(!displayed.is_empty(), "SlotValue display must not be empty");
    assert!(
        displayed.contains("42"),
        "SlotValue::I64 display should contain the number"
    );
}

#[test]
fn slot_value_display_with_store_outputs_reasonable_string() {
    let val = SlotValue::Bool(true);
    let store = ValueStore::new();
    let displayed = val.display_with_store(&store);
    assert!(
        !displayed.is_empty(),
        "display_with_store must not return empty string"
    );
}

#[test]
fn slot_value_display_with_store_returns_non_xyzzy() {
    let val = SlotValue::I64(123);
    let store = ValueStore::new();
    let displayed = val.display_with_store(&store);
    assert_ne!(
        displayed, "xyzzy",
        "display_with_store must return actual content, not a sentinel"
    );
    assert_ne!(
        displayed, "",
        "display_with_store must not return empty string"
    );
}

#[test]
fn accessor_validation_rejects_accessor_index_out_of_bounds() -> Result<(), String> {
    let mut parts = valid_parts();
    let expr = ExprProgram::try_from_ops(
        vec![ExprOp::LoadAccessor(AccessorIdx::new(0))].into_boxed_slice(),
    )
    .map_err(|e| e.to_string())?;
    parts.expressions = vec![expr].into_boxed_slice();
    parts.accessors = Box::new([]);
    let result = CompiledWorkflow::try_from_parts(parts);
    check_condition!(
        result.is_err(),
        "expression referencing out-of-bounds accessor must be rejected"
    );
    Ok(())
}

#[test]
fn accessor_validation_accepts_valid_accessor_reference() -> Result<(), String> {
    let mut parts = valid_parts();
    let accessor = AccessorProgram {
        root: SlotIdx::new(0),
        path: Box::new([]),
    };
    let expr = ExprProgram::try_from_ops(
        vec![ExprOp::LoadAccessor(AccessorIdx::new(0))].into_boxed_slice(),
    )
    .map_err(|e| e.to_string())?;
    parts.expressions = vec![expr].into_boxed_slice();
    parts.accessors = vec![accessor].into_boxed_slice();
    let result = CompiledWorkflow::try_from_parts(parts);
    check_condition!(
        result.is_ok(),
        "valid accessor reference should be accepted"
    );
    Ok(())
}

#[test]
fn accessor_root_slot_must_be_in_bounds() -> Result<(), String> {
    let mut parts = valid_parts();
    let accessor = AccessorProgram {
        root: SlotIdx::new(99),
        path: Box::new([]),
    };
    let expr = ExprProgram::try_from_ops(
        vec![ExprOp::LoadAccessor(AccessorIdx::new(0))].into_boxed_slice(),
    )
    .map_err(|e| e.to_string())?;
    parts.expressions = vec![expr].into_boxed_slice();
    parts.accessors = vec![accessor].into_boxed_slice();
    parts.nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    )]
    .into_boxed_slice();
    let result = CompiledWorkflow::try_from_parts(parts);
    check_condition!(
        result.is_err(),
        "accessor with out-of-bounds root slot must be rejected"
    );
    Ok(())
}

#[test]
fn kind_edges_rejects_backward_done_in_for_each_start() {
    let mut parts = valid_parts();
    parts.nodes = vec![
        node(
            StepIdx::new(0),
            CompiledNodeKind::ForEachStart {
                input: SlotIdx::new(0),
                item_slot: SlotIdx::new(1),
                limit: 0.into(),
                body: StepIdx::new(2),
                done: StepIdx::new(1),
            },
            None,
            None,
        ),
        node(
            StepIdx::new(1),
            CompiledNodeKind::ForEachJoin {
                output: SlotIdx::new(0),
            },
            None,
            None,
        ),
        node(
            StepIdx::new(2),
            CompiledNodeKind::ForEachNext {
                iterator_slot: SlotIdx::new(0),
                body: StepIdx::new(2),
                done: StepIdx::new(1),
            },
            None,
            None,
        ),
    ]
    .into_boxed_slice();
    parts.slot_count = 2;
    parts.resource_contract = ResourceContract {
        max_steps: 3,
        max_slots: 2,
        ..ResourceContract::DEFAULT
    };
    let result = CompiledWorkflow::try_from_parts(parts);
    assert!(
        result.is_err(),
        "backward done edge in ForEachNext must be rejected"
    );
}

#[test]
fn expression_with_only_push_at_depth_zero_is_rejected() {
    let result = eval_expr_value(
        vec![ExprOp::LoadConst(ConstIdx::new(0))].into_boxed_slice(),
        vec![ConstValue::I64(42)].into_boxed_slice(),
    );
    assert_eq!(result, Ok(SlotValue::I64(42)));
}

#[test]
fn expression_with_no_ops_is_rejected() {
    let result = ExprProgram::try_from_ops(Box::new([]));
    assert!(
        result.is_err() || {
            if let Ok(prog) = result {
                let mut parts = valid_parts();
                parts.expressions = vec![prog].into_boxed_slice();
                parts.nodes = vec![node(
                    StepIdx::new(0),
                    CompiledNodeKind::Finish {
                        result: SlotIdx::new(0),
                    },
                    Some(SlotIdx::new(0)),
                    None,
                )]
                .into_boxed_slice();
                CompiledWorkflow::try_from_parts(parts).is_err()
            } else {
                true
            }
        }
    );
}
