#![forbid(unsafe_code)]
use super::{
    kani_gate_08_accessor::workflow_parts_with_accessors, kani_idempotency_contract::contract,
};
use crate::shared::ValidationPipeline;
use vb_core::ids::{ConstIdx, SlotIdx, StepIdx};
use vb_core::value::ConstValue;
use vb_core::workflow::{CompiledNodeKind as Kind, node};

#[kani::proof]
fn kani_pipeline_composition_soundness() {
    // A producer, one contracted action and a terminal consumer exercise
    // both data flow and the resume edge. Leave every entry ID reachable.
    let contract = contract();
    // Gate 10 rejects the reserved Do action ID even when the contract matches.
    let sentinel = contract.id.get() == u16::MAX;
    let mut parts = workflow_parts_with_accessors(Box::new([]), 2, 0);
    parts.entry = kani::any();
    parts.resource_contract.max_expr_stack = 1;
    parts.constants = Box::new([ConstValue::Bool(kani::any())]);
    parts.nodes = Box::new([
        node(
            StepIdx::ZERO,
            Kind::SetConst {
                value: ConstIdx::new(0),
            },
            Some(SlotIdx::ZERO),
            Some(StepIdx::new(1)),
        ),
        node(
            StepIdx::new(1),
            Kind::Do {
                action: contract.id,
                input: SlotIdx::ZERO,
            },
            Some(SlotIdx::new(1)),
            Some(StepIdx::new(2)),
        ),
        node(
            StepIdx::new(2),
            Kind::Finish {
                result: SlotIdx::new(1),
            },
            None,
            None,
        ),
    ]);
    let result = ValidationPipeline::default().validate_with_contracts(&parts, &[contract]);
    if result.is_ok() {
        assert!(
            parts.entry.as_usize() < parts.nodes.len(),
            "entry must be valid when validation passes"
        );
    }
    if sentinel {
        assert!(matches!(
            result,
            Err(crate::ValidationError::NodeKindConstraintViolation { node_index: 1, .. })
        ));
    } else if parts.entry == StepIdx::ZERO {
        assert!(result.is_ok());
    }
    std::mem::forget(parts);
}

#[kani::proof]
fn sentinel_precedes_invalid_entry() {
    use crate::shared::Gate;
    let pipeline = ValidationPipeline::default();
    let contract = contract();
    let action = contract.id;
    let sentinel = action.get() == u16::MAX;
    let entry: StepIdx = kani::any();
    // Project the varying Do and entry checks of the native three-node fixture.
    let result = pipeline.compose(Some(std::slice::from_ref(&contract)), |gate| match gate {
        Gate::NodeKind => crate::gates::gate_10::values::check_action_id(1, action),
        Gate::LoopGraph => crate::gates::gate_11_spans::check_step_in_range(entry, 3, 0, "entry"),
        _ => Ok(()),
    });
    if result.is_ok() {
        assert!(
            entry.as_usize() < 3,
            "entry must be valid when validation passes"
        );
    }
    if sentinel {
        assert!(matches!(
            result,
            Err(crate::ValidationError::NodeKindConstraintViolation { node_index: 1, .. })
        ));
    } else if entry.as_usize() < 3 {
        assert!(result.is_ok());
    } else {
        assert!(matches!(
            result,
            Err(crate::ValidationError::LoopBodyStepOutOfRange { .. })
        ));
    }
}
