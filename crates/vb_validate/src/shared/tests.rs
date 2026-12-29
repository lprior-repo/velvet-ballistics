#[cfg(test)]
use crate::ValidationError;
#[cfg(test)]
use crate::shared::{ValidationPipeline, validate};
#[cfg(test)]
use crate::test_helpers::{finish_node, make_parts};
#[cfg(test)]
use vb_core::ids::{SlotIdx, StepIdx};
#[cfg(test)]
use vb_core::workflow::CompiledNodeKind;

#[test]
fn pipeline_default_is_all_gates() {
    let pipeline = ValidationPipeline::default();
    assert!(pipeline.gate_07_expression_stack);
    assert!(pipeline.gate_08_accessor_paths);
    assert!(pipeline.gate_09_slot_references);
    assert!(pipeline.gate_10_node_kind_specific);
    assert!(pipeline.gate_11_loop_body_graph);
    assert!(pipeline.gate_12_action_contracts);
    assert!(pipeline.gate_13_no_slot_cycles);
    assert!(pipeline.gate_14_slot_type_consistency);
    assert!(pipeline.gate_15_determinism_proof);
}

#[test]
fn validate_convenience_passes_valid_parts() {
    let mut parts = make_parts(vec![finish_node(0, 0)], 1);
    parts.input_slots = Box::new([vb_core::workflow::CompiledInputSlot {
        slot: SlotIdx::new(0),
        kind: vb_core::workflow::InputSlotKind::Any,
        constraint: vb_core::workflow::CompiledInputConstraint::required(),
    }]);
    assert_eq!(validate(&parts), Ok(()));
}

#[test]
fn validate_convenience_catches_bad_slot_reference() {
    let node = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Nop,
        Some(SlotIdx::new(99)),
        None,
    );
    let parts = make_parts(vec![node], 1);
    assert!(matches!(
        validate(&parts),
        Err(ValidationError::SlotReferenceOutOfRange { .. })
    ));
}

#[test]
fn selective_gates_skip_disabled() {
    let node = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Nop,
        Some(SlotIdx::new(99)),
        None,
    );
    let parts = make_parts(vec![node], 1);
    let pipeline = ValidationPipeline {
        gate_07_expression_stack: false,
        gate_08_accessor_paths: false,
        gate_09_slot_references: false,
        gate_10_node_kind_specific: false,
        gate_11_loop_body_graph: false,
        gate_12_action_contracts: false,
        gate_13_no_slot_cycles: false,
        gate_14_slot_type_consistency: false,
        gate_15_determinism_proof: false,
    };
    assert_eq!(pipeline.validate(&parts), Ok(()));
}

#[test]
fn pipeline_short_circuits_on_first_error() {
    let node = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Nop,
        Some(SlotIdx::new(99)),
        None,
    );
    let parts = make_parts(vec![node], 1);
    let result = ValidationPipeline::default().validate(&parts);
    assert!(matches!(
        result,
        Err(ValidationError::SlotReferenceOutOfRange { .. })
    ));
}

#[test]
fn contracted_pipeline_preserves_error_precedence() {
    for action in [0, 1, u16::MAX - 1, u16::MAX] {
        for entry in [0, 1, 2, 3, u16::MAX] {
            for value in [false, true] {
                check_contracted_pipeline(action, entry, value);
            }
        }
    }
}

fn check_contracted_pipeline(action: u16, entry: u16, value: bool) {
    use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
    use vb_core::ids::{ActionId, ConstIdx};
    use vb_core::value::ConstValue;
    use vb_core::workflow::{CompiledNodeKind as Kind, node};
    let contract = ActionContract {
        id: ActionId::new(action),
        name: ActionName::from_static_infallible("test-action"),
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    };
    // Gate 10 rejects the reserved Do action ID even when the contract matches.
    let sentinel = contract.id.get() == u16::MAX;
    let mut parts = make_parts(Vec::new(), 2);
    parts.entry = StepIdx::new(entry);
    parts.resource_contract.max_expr_stack = 1;
    parts.constants = Box::new([ConstValue::Bool(value)]);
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
    } else if entry >= 3 {
        assert_eq!(
            result,
            Err(crate::ValidationError::LoopBodyStepOutOfRange {
                step: usize::from(entry),
                node_count: 3,
                source_node: 0,
                label: "entry".to_owned(),
            })
        );
    } else if parts.entry == StepIdx::ZERO {
        assert!(result.is_ok());
    }
}
