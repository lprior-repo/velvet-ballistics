use crate::engine::validate::{
    validate_compiled_workflow, validate_node_bounds, validate_resource_contract,
};
use crate::ids::{ConstIdx, SlotIdx, StepIdx, WorkflowDigest};
use crate::value::ConstValue;
use crate::workflow::{
    CompiledInputConstraint, CompiledInputSlot, CompiledNodeKind, ContractResource, InputSlotKind,
    ResourceContract, WorkflowError, WorkflowParts, node,
};

fn valid_parts() -> WorkflowParts {
    WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([CompiledInputSlot {
            slot: SlotIdx::new(0),
            kind: InputSlotKind::Any,
            constraint: CompiledInputConstraint::required(),
        }]),
        name: Box::<str>::from("test"),
        digest: WorkflowDigest::from_bytes([0x00; 32]),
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
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    }
}

#[test]
fn validate_compiled_workflow_accepts_valid_parts() {
    let parts = valid_parts();
    let result = validate_compiled_workflow(&parts);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_compiled_workflow_rejects_empty_nodes() {
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        nodes: Box::new([]),
        ..valid_parts()
    };
    let result = validate_compiled_workflow(&parts);
    assert_eq!(result, Err(WorkflowError::EmptyNodes));
}

#[test]
fn validate_compiled_workflow_rejects_entry_out_of_bounds() {
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        entry: StepIdx::new(99),
        ..valid_parts()
    };
    let result = validate_compiled_workflow(&parts);
    assert_eq!(
        result,
        Err(WorkflowError::EntryOutOfBounds {
            entry: StepIdx::new(99)
        })
    );
}

#[test]
fn validate_compiled_workflow_rejects_node_id_mismatch() {
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        nodes: vec![node(StepIdx::new(5), CompiledNodeKind::Nop, None, None)].into_boxed_slice(),
        ..valid_parts()
    };
    let result = validate_compiled_workflow(&parts);
    assert_eq!(
        result,
        Err(WorkflowError::NodeIdMismatch {
            expected: StepIdx::new(0),
            actual: StepIdx::new(5),
        })
    );
}

#[test]
fn validate_compiled_workflow_rejects_unreachable_node() {
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        nodes: vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                None,
                None,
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
        ..valid_parts()
    };
    let result = validate_compiled_workflow(&parts);
    assert_eq!(
        result,
        Err(WorkflowError::UnreachableNode {
            step: StepIdx::new(1)
        })
    );
}

#[test]
fn validate_resource_contract_accepts_default_contract() {
    let parts = valid_parts();
    let result = validate_resource_contract(&parts);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_resource_contract_rejects_max_steps_over_limit() {
    let mut parts = valid_parts();
    parts.resource_contract.max_steps = u16::MAX;
    let limit = crate::limits::MAX_STEPS_PER_WORKFLOW;
    if usize::from(u16::MAX) > limit {
        let result = validate_resource_contract(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::ResourceContractTooLarge {
                resource: ContractResource::Steps,
            })
        );
    }
}

#[test]
fn validate_resource_contract_rejects_max_slots_over_limit() {
    let mut parts = valid_parts();
    parts.resource_contract.max_slots = u16::MAX;
    let limit = crate::limits::MAX_SLOTS_PER_WORKFLOW;
    if usize::from(u16::MAX) > limit {
        let result = validate_resource_contract(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::ResourceContractTooLarge {
                resource: ContractResource::Slots,
            })
        );
    }
}

#[test]
fn validate_resource_contract_rejects_max_constants_over_limit() {
    let mut parts = valid_parts();
    parts.resource_contract.max_constants = u16::MAX;
    let limit = crate::limits::MAX_CONSTANTS;
    if usize::from(u16::MAX) > limit {
        let result = validate_resource_contract(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::ResourceContractTooLarge {
                resource: ContractResource::Constants,
            })
        );
    }
}

#[test]
fn validate_resource_contract_rejects_max_accessors_over_limit() {
    let mut parts = valid_parts();
    parts.resource_contract.max_accessors = u16::MAX;
    let limit = crate::limits::MAX_ACCESSORS;
    if usize::from(u16::MAX) > limit {
        let result = validate_resource_contract(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::ResourceContractTooLarge {
                resource: ContractResource::Accessors,
            })
        );
    }
}

#[test]
fn validate_resource_contract_rejects_max_expressions_over_limit() {
    let mut parts = valid_parts();
    parts.resource_contract.max_expressions = u16::MAX;
    let limit = crate::limits::MAX_EXPRESSIONS;
    if usize::from(u16::MAX) > limit {
        let result = validate_resource_contract(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::ResourceContractTooLarge {
                resource: ContractResource::Expressions,
            })
        );
    }
}

#[test]
fn validate_resource_contract_rejects_max_expr_stack_over_limit() {
    let mut parts = valid_parts();
    parts.resource_contract.max_expr_stack = u8::MAX;
    let limit = crate::limits::MAX_EXPRESSION_STACK;
    if u8::MAX > limit {
        let result = validate_resource_contract(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::ResourceContractTooLarge {
                resource: ContractResource::ExprStack,
            })
        );
    }
}

#[test]
fn validate_node_bounds_accepts_valid_linear_chain() {
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        nodes: vec![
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
        ]
        .into_boxed_slice(),
        ..valid_parts()
    };
    let result = validate_node_bounds(&parts);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_node_bounds_rejects_node_id_out_of_bounds() {
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        nodes: vec![node(StepIdx::new(5), CompiledNodeKind::Nop, None, None)].into_boxed_slice(),
        ..valid_parts()
    };
    let result = validate_node_bounds(&parts);
    assert_eq!(
        result,
        Err(WorkflowError::StepOutOfBounds {
            step: StepIdx::new(5)
        })
    );
}

#[test]
fn validate_node_bounds_rejects_next_step_out_of_bounds() {
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        nodes: vec![node(
            StepIdx::new(0),
            CompiledNodeKind::Nop,
            None,
            Some(StepIdx::new(99)),
        )]
        .into_boxed_slice(),
        ..valid_parts()
    };
    let result = validate_node_bounds(&parts);
    assert_eq!(
        result,
        Err(WorkflowError::StepOutOfBounds {
            step: StepIdx::new(99)
        })
    );
}

#[test]
fn validate_node_bounds_accepts_single_node_with_no_next() {
    let parts = valid_parts();
    let result = validate_node_bounds(&parts);
    assert_eq!(result, Ok(()));
}

#[test]
fn all_validators_accept_minimal_valid_parts() {
    let parts = valid_parts();
    assert_eq!(validate_compiled_workflow(&parts), Ok(()));
    assert_eq!(validate_resource_contract(&parts), Ok(()));
    assert_eq!(validate_node_bounds(&parts), Ok(()));
}

#[test]
fn all_validators_accept_three_node_linear_chain() {
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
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
                CompiledNodeKind::Nop,
                None,
                Some(StepIdx::new(2)),
            ),
            node(
                StepIdx::new(2),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                None,
                None,
            ),
        ]
        .into_boxed_slice(),
        constants: vec![ConstValue::I64(42)].into_boxed_slice(),
        ..valid_parts()
    };
    assert_eq!(validate_compiled_workflow(&parts), Ok(()));
    assert_eq!(validate_resource_contract(&parts), Ok(()));
    assert_eq!(validate_node_bounds(&parts), Ok(()));
}

mod differential_contract_tests;
mod red_phase_behavior_tests;
mod red_phase_cycle_detection_tests;
mod red_phase_tests;
