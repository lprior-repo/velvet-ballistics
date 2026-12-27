#![forbid(unsafe_code)]

use vb_core::ids::{SlotIdx, StepIdx, SymbolId};
use vb_core::workflow::{
    AccessorProgram, CompiledNode, CompiledNodeKind, PathSegment, ResourceContract, WorkflowParts,
    node,
};
use vb_validate::shared::{ValidationPipeline, validate};

fn make_parts(slot_count: u16, symbols_count: u32) -> WorkflowParts {
    WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::from("test"),
        digest: vb_core::ids::WorkflowDigest::from_bytes([0u8; 32]),
        nodes: Box::new([
            node(
                StepIdx::new(0),
                CompiledNodeKind::SetConst {
                    value: vb_core::ConstIdx::new(0),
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
        ]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([vb_core::ConstValue::Null]),
        slot_count,
        symbols_count,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    }
}

#[allow(dead_code)]
fn finish_node(index: u16, result_slot: u16) -> CompiledNode {
    node(
        StepIdx::new(index),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(result_slot),
        },
        None,
        if index == 0 {
            Some(StepIdx::new(1))
        } else {
            None
        },
    )
}

#[allow(dead_code)]
fn nop_node(index: u16) -> CompiledNode {
    node(
        StepIdx::new(index),
        CompiledNodeKind::Nop,
        None,
        Some(StepIdx::new(index.saturating_add(1))),
    )
}

fn accessor(root: u16, path: Vec<PathSegment>) -> AccessorProgram {
    AccessorProgram {
        root: SlotIdx::new(root),
        path: path.into_boxed_slice(),
    }
}

#[test]
fn pipeline_validate_rejects_accessor_symbol_out_of_bounds() {
    let mut parts = make_parts(1, 5);
    parts.accessors = Box::new([accessor(0, vec![PathSegment::Field(SymbolId::new(7))])]);

    let result = validate(&parts);
    assert!(
        matches!(
            &result,
            Err(vb_validate::ValidationError::AccessorSymbolOutOfBounds {
                accessor_index: 0,
                segment_index: 0,
                symbol: 7,
                symbols_count: 5,
            })
        ),
        "expected AccessorSymbolOutOfBounds for accessor_index=0, symbol=7, symbols_count=5, got {result:?}"
    );
}

#[test]
fn pipeline_validate_rejects_second_accessor_symbol_out_of_bounds() {
    let mut parts = make_parts(2, 3);
    parts.accessors = Box::new([
        accessor(0, vec![PathSegment::Field(SymbolId::new(0))]),
        accessor(1, vec![PathSegment::Field(SymbolId::new(99))]),
    ]);

    let result = validate(&parts);
    assert!(
        matches!(
            &result,
            Err(vb_validate::ValidationError::AccessorSymbolOutOfBounds {
                accessor_index: 1,
                segment_index: 0,
                symbol: 99,
                symbols_count: 3,
            })
        ),
        "expected AccessorSymbolOutOfBounds for accessor_index=1, symbol=99, symbols_count=3, got {result:?}"
    );
}

#[test]
fn pipeline_validate_rejects_deep_accessor_segment_symbol_out_of_bounds() {
    let mut parts = make_parts(1, 5);
    parts.accessors = Box::new([accessor(
        0,
        vec![
            PathSegment::Field(SymbolId::new(2)),
            PathSegment::Field(SymbolId::new(10)),
        ],
    )]);

    let result = validate(&parts);
    assert!(
        matches!(
            &result,
            Err(vb_validate::ValidationError::AccessorSymbolOutOfBounds {
                accessor_index: 0,
                segment_index: 1,
                symbol: 10,
                symbols_count: 5,
            })
        ),
        "expected AccessorSymbolOutOfBounds at segment_index=1, symbol=10, symbols_count=5, got {result:?}"
    );
}

#[test]
fn pipeline_validate_accepts_accessor_symbols_in_bounds() {
    let mut parts = make_parts(2, 10);
    parts.accessors = Box::new([
        accessor(0, vec![PathSegment::Field(SymbolId::new(0))]),
        accessor(1, vec![PathSegment::Field(SymbolId::new(9))]),
    ]);

    assert!(
        validate(&parts).is_ok(),
        "expected Ok for valid accessor symbols"
    );
}

#[test]
fn pipeline_validate_rejects_accessor_root_out_of_range() {
    let mut parts = make_parts(1, 0);
    parts.accessors = Box::new([accessor(5, vec![])]);

    let result = validate(&parts);
    assert!(
        matches!(
            &result,
            Err(vb_validate::ValidationError::AccessorSlotOutOfRange {
                accessor_index: 0,
                slot: 5,
                slot_count: 1,
            })
        ),
        "expected AccessorSlotOutOfRange, got {result:?}"
    );
}

#[test]
fn pipeline_validate_runs_gates_in_order_short_circuits() {
    let mut parts = make_parts(1, 0);
    parts.accessors = Box::new([accessor(99, vec![])]);
    parts.slot_count = 1;

    let result = validate(&parts);
    assert!(
        matches!(
            &result,
            Err(vb_validate::ValidationError::AccessorSlotOutOfRange { .. })
        ),
        "expected first error from gate 8 (accessor root), got {result:?}"
    );
}

#[test]
fn pipeline_validate_all_gates_disabled_accepts_anything() {
    let mut parts = make_parts(1, 0);
    parts.accessors = Box::new([accessor(99, vec![])]);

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
    assert!(
        pipeline.validate(&parts).is_ok(),
        "pipeline with no gates should return Ok even for malformed parts"
    );
}

#[test]
fn pipeline_validate_rejects_slot_reference_out_of_range() {
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::from("test"),
        digest: vb_core::ids::WorkflowDigest::from_bytes([0u8; 32]),
        nodes: Box::new([node(
            StepIdx::new(0),
            CompiledNodeKind::Nop,
            Some(SlotIdx::new(99)),
            None,
        )]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    };

    let result = validate(&parts);
    assert!(
        matches!(
            &result,
            Err(vb_validate::ValidationError::SlotReferenceOutOfRange {
                slot: 99,
                slot_count: 1,
                ..
            })
        ),
        "expected SlotReferenceOutOfRange, got {result:?}"
    );
}

#[test]
fn pipeline_validate_rejects_expression_stack_exceeds_limit() {
    let mut parts = make_parts(1, 0);
    let contract = vb_core::workflow::ResourceContract {
        max_expr_stack: 128,
        ..ResourceContract::DEFAULT
    };
    parts.resource_contract = contract;

    let result = validate(&parts);
    assert!(
        matches!(
            &result,
            Err(vb_validate::ValidationError::ExpressionStackExceeded {
                declared: 128,
                limit: 64
            })
        ),
        "expected ExpressionStackExceeded {{ declared: 128, limit: 64 }}, got {result:?}"
    );
}

#[test]
fn pipeline_validate_is_deterministic() {
    let mut parts = make_parts(1, 5);
    parts.accessors = Box::new([accessor(0, vec![PathSegment::Field(SymbolId::new(99))])]);

    let result1 = validate(&parts);
    let result2 = validate(&parts);
    let result3 = validate(&parts);

    assert_eq!(result1, result2, "validate must be deterministic");
    assert_eq!(result2, result3, "validate must be deterministic");
}

#[test]
fn pipeline_validate_does_not_produce_workflow_error() {
    let mut parts = make_parts(1, 0);
    parts.resource_contract = vb_core::workflow::ResourceContract {
        max_steps: 0,
        ..ResourceContract::DEFAULT
    };

    let result = validate(&parts);
    assert!(
        result.is_ok(),
        "vb_validate pipeline should not reject parts based on resource contract; that is vb_core's job"
    );
}
