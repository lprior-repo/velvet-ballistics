#[cfg(test)]
use crate::errors::CoreError;
use crate::frame::RunFrame;
use crate::ids::{
    AccessorIdx, ConstIdx, ExprIdx, ListId, RunId, SlotIdx, StepIdx, SymbolId, WorkflowDigest,
};
use crate::limits::MAX_EXPRESSION_STACK;
use crate::replay::{ReplayError, eval_expr_for_replay};
use crate::value::{ConstValue, FiniteF64, SlotValue, Taint};
use crate::value_store::ValueStore;
use crate::workflow::{
    AccessorProgram, CompiledInputConstraint, CompiledInputSlot, CompiledNode, CompiledNodeKind,
    ExprOp, ExprProgram, InputSlotKind, PathSegment, ResourceContract, WorkflowParts,
    check_expr_stack_bound, node,
};

use super::core::eval_expr_op;
use super::stack::ExprStack;

fn make_plan(
    nodes: Vec<CompiledNode>,
    constants: Vec<ConstValue>,
    expressions: Vec<ExprProgram>,
    accessors: Vec<AccessorProgram>,
) -> Result<crate::workflow::CompiledWorkflow, CoreError> {
    crate::workflow::CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([CompiledInputSlot {
            slot: SlotIdx::new(0),
            kind: InputSlotKind::Any,
            constraint: CompiledInputConstraint::required(),
        }]),
        name: "test_ops".into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: nodes.into(),
        expressions: expressions.into(),
        accessors: accessors.into(),
        constants: constants.into(),
        slot_count: 8,
        symbols_count: 1,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
    .map_err(|_| CoreError::InvalidCompiledWorkflow {
        reason: "test workflow validation failed",
    })
}

fn make_expr_program(ops: Vec<ExprOp>) -> Result<ExprProgram, CoreError> {
    let max_stack = check_expr_stack_bound(&ops, MAX_EXPRESSION_STACK)?;
    ExprProgram::try_from_parts(ops.into(), max_stack)
}

fn make_frame(slot_count: u16) -> Result<RunFrame, CoreError> {
    RunFrame::new(RunId::new(0), StepIdx::new(0), 2, slot_count)
}

fn make_minimal_plan_with_constants(
    constants: Vec<ConstValue>,
) -> Result<crate::workflow::CompiledWorkflow, CoreError> {
    make_plan(
        vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::Nop,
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
        ],
        constants,
        vec![],
        vec![],
    )
}

fn replay_err_to_core(e: ReplayError) -> CoreError {
    match e {
        ReplayError::StepNotFound { step } => CoreError::InvalidProgramCounter { step },
        ReplayError::SlotNotAvailable { slot } => CoreError::SlotOutOfBounds { slot },
        ReplayError::ExpressionEvalFailed { step } => CoreError::InvalidProgramCounter { step },
        ReplayError::NonDeterministicStep { step, .. } => CoreError::InvalidProgramCounter { step },
        ReplayError::IterationLimitExceeded { resource } => {
            CoreError::IterationLimitExceeded { resource }
        }
        ReplayError::Internal { reason } => CoreError::InternalInvariantViolation {
            reason: reason.into(),
        },
        ReplayError::Engine(error) => error,
    }
}

/// The production operand stack, with the error type these tests compare.
struct ReplayExprStack(ExprStack);

impl ReplayExprStack {
    fn new(capacity: u8) -> Result<Self, ReplayError> {
        ExprStack::new(capacity)
            .map(Self)
            .map_err(ReplayError::Engine)
    }
    fn push(&mut self, value: SlotValue) -> Result<(), ReplayError> {
        self.0.push(value).map_err(ReplayError::Engine)
    }
    fn pop(&mut self) -> Result<SlotValue, ReplayError> {
        self.0.pop().map_err(ReplayError::Engine)
    }
    fn push_tainted(&mut self, value: SlotValue, taint: Taint) -> Result<(), ReplayError> {
        self.0
            .push_tainted(value, taint)
            .map_err(ReplayError::Engine)
    }
    fn pop_tainted(&mut self) -> Result<(SlotValue, Taint), ReplayError> {
        self.0.pop_tainted().map_err(ReplayError::Engine)
    }
}

/// One operation of the production evaluator. The shared tests below only ask
/// that a failing operation fails; exact errors are compared on `forward`.
fn eval_replay_op(
    plan: &crate::workflow::CompiledWorkflow,
    run: &RunFrame,
    store: &mut ValueStore,
    op: ExprOp,
    stack: &mut ReplayExprStack,
    taint: &mut Taint,
) -> Result<(), ReplayError> {
    eval_expr_op(plan, run, store, op, &mut stack.0, taint)
        .map_err(|_| ReplayError::ExpressionEvalFailed { step: run.pc() })
}

include!("tests/load_and_eval_expr.rs");
include!("tests/blackhat_mixed_ce003.rs");
include!("tests/helper_contract_recovery.rs");

#[test]
fn replay_reports_the_failing_step_and_evaluator_keeps_overflow()
-> Result<(), Box<dyn std::error::Error>> {
    for (left, op, right, overflow) in [
        (i64::MAX, ExprOp::Div, ConstValue::I64(0), false),
        (i64::MAX, ExprOp::Add, ConstValue::Bool(true), false),
        (i64::MAX, ExprOp::Add, ConstValue::I64(1), true),
        (i64::MIN, ExprOp::Add, ConstValue::I64(-1), true),
    ] {
        let expression = make_expr_program(vec![
            ExprOp::LoadConst(ConstIdx::new(0)),
            ExprOp::LoadConst(ConstIdx::new(1)),
            op,
        ])?;
        let nodes = vec![
            node(
                StepIdx::ZERO,
                CompiledNodeKind::Nop,
                None,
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
        ];
        let constants = vec![ConstValue::I64(left), right];
        let plan = make_plan(nodes, constants, vec![expression], vec![])?;
        for step in [StepIdx::new(1), StepIdx::ZERO] {
            let run = RunFrame::new(RunId::new(1), step, 2, 8)?;
            let mut store = ValueStore::new();
            if overflow {
                check_assert_eq!(
                    crate::engine::eval_expr_with_store(&plan, &run, &mut store, ExprIdx::new(0)),
                    Err(CoreError::IntegerOverflow)
                );
            }
            let expected = ReplayError::ExpressionEvalFailed { step };
            check_assert_eq!(
                eval_expr_for_replay(&plan, &run, &mut store, ExprIdx::new(0)),
                Err(expected)
            );
        }
    }
    Ok(())
}
