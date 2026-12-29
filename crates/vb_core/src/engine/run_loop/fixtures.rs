//! Two-node plans for testing grant consumption and suspension at dispatch.
use crate::RunFrame;
use crate::ids::{ActionId, ConstIdx, RunId, SlotIdx, StepIdx, WorkflowDigest};
use crate::value::ConstValue;
use crate::workflow::{
    CompiledInputConstraint, CompiledInputSlot, CompiledNodeKind, CompiledWorkflow, InputSlotKind,
    WorkflowParts, node,
};

pub(super) fn two_step_workflow(value: ConstValue) -> Result<CompiledWorkflow, String> {
    let mut parts = two_step_parts(
        "run_loop_test",
        0x99,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
    );
    parts.constants = Box::new([value]);
    CompiledWorkflow::try_from_parts(parts).map_err(|e| e.to_string())
}

pub(super) fn suspending_workflow() -> Result<CompiledWorkflow, String> {
    let mut parts = two_step_parts(
        "do_suspend",
        0xDD,
        CompiledNodeKind::Do {
            action: ActionId::new(1),
            input: SlotIdx::ZERO,
        },
    );
    parts.input_slots = Box::new([CompiledInputSlot {
        slot: SlotIdx::ZERO,
        kind: InputSlotKind::Any,
        constraint: CompiledInputConstraint::required(),
    }]);
    CompiledWorkflow::try_from_parts(parts).map_err(|e| e.to_string())
}

fn two_step_parts(name: &str, digest: u8, first: CompiledNodeKind) -> WorkflowParts {
    let finish = StepIdx::new(1);
    let result = SlotIdx::ZERO;
    WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: name.into(),
        digest: WorkflowDigest::from_bytes([digest; 32]),
        nodes: Box::new([
            node(StepIdx::ZERO, first, Some(result), Some(finish)),
            node(finish, CompiledNodeKind::Finish { result }, None, None),
        ]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: crate::ResourceContract::DEFAULT,
        step_names: Box::new([]),
    }
}

pub(super) fn test_frame(workflow: &CompiledWorkflow) -> Result<RunFrame, String> {
    RunFrame::new(
        RunId::new(1),
        workflow.entry(),
        workflow.node_count(),
        workflow.slot_count(),
    )
    .map_err(|e| e.to_string())
}
