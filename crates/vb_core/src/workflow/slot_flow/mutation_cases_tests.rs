use super::validate_slot_flow;
use crate::ids::{ExprIdx, SlotIdx, StepIdx, WorkflowDigest};
use crate::value::ConstValue;
use crate::workflow::{
    CompiledInputConstraint, CompiledInputSlot, CompiledNode, CompiledNodeKind as K, ExprOp,
    ExprProgram, InputSlotKind, ResourceContract, SlotFlowFailure, WorkflowParts,
};

mod expression_cases;
mod transfer_cases;

pub(super) type TestResult = Result<(), Box<dyn std::error::Error>>;

pub(super) fn slot(raw: u16) -> SlotIdx {
    SlotIdx::new(raw)
}

pub(super) fn step(raw: u16) -> StepIdx {
    StepIdx::new(raw)
}

pub(super) fn node(id: u16, kind: K, out: Option<u16>, next: Option<u16>) -> CompiledNode {
    crate::workflow::node(step(id), kind, out.map(slot), next.map(step))
}

pub(super) fn finish(id: u16, result: u16) -> CompiledNode {
    node(
        id,
        K::Finish {
            result: slot(result),
        },
        None,
        None,
    )
}

pub(super) fn parts(nodes: Vec<CompiledNode>, slots: u16) -> WorkflowParts {
    WorkflowParts {
        name: "slot-flow".into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: nodes.into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([] as [ConstValue; 0]),
        slot_count: slots,
        symbols_count: 0,
        entry: step(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
        input_slots: Box::new([]),
    }
}

pub(super) fn declare(p: &mut WorkflowParts, raw: u16, kind: InputSlotKind) {
    let mut inputs = p.input_slots.to_vec();
    inputs.push(CompiledInputSlot {
        slot: slot(raw),
        kind,
        constraint: CompiledInputConstraint::required(),
    });
    p.input_slots = inputs.into_boxed_slice();
}

pub(super) fn verdict(p: &WorkflowParts) -> Result<(), SlotFlowFailure> {
    validate_slot_flow(p).map_err(|error| error.reason)
}

pub(super) fn accepts(p: &WorkflowParts) -> TestResult {
    match verdict(p) {
        Ok(()) => Ok(()),
        Err(reason) => Err(format!("expected acceptance, got {reason:?}").into()),
    }
}

pub(super) fn rejects(p: &WorkflowParts, expected: SlotFlowFailure) -> TestResult {
    match verdict(p) {
        Err(reason) if reason == expected => Ok(()),
        other => Err(format!("expected {expected:?}, got {other:?}").into()),
    }
}

pub(super) fn expression_parts(
    ops: Vec<ExprOp>,
    inputs: &[InputSlotKind],
    consumer: K,
) -> Result<WorkflowParts, Box<dyn std::error::Error>> {
    let mut p = parts(
        vec![
            node(
                0,
                K::EvalExpr {
                    expr: ExprIdx::new(0),
                },
                Some(2),
                Some(1),
            ),
            node(1, consumer, None, Some(2)),
            finish(2, 2),
        ],
        3,
    );
    for (raw, kind) in inputs.iter().enumerate() {
        declare(&mut p, u16::try_from(raw)?, *kind);
    }
    p.expressions = Box::new([ExprProgram::try_from_ops(ops.into_boxed_slice())?]);
    Ok(p)
}
