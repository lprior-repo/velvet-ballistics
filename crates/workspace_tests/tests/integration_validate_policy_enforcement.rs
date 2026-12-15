#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::ensure;

use vb_core::ids::{ConstIdx, SlotIdx, StepIdx, SymbolId};
use vb_core::value::ConstValue;
use vb_core::workflow::{
    AccessorProgram, CompiledNode, CompiledNodeKind, ExprOp, ExprProgram, PathSegment,
};
use vb_validate::ValidationError;
use vb_validate::shared::{ValidationPipeline, validate};

#[path = "routing_support/support.rs"]
mod routing_support;
use routing_support::{finish_node, make_parts_full as make_parts};

fn nop_node(index: u16) -> CompiledNode {
    vb_core::workflow::node(
        StepIdx::new(index),
        CompiledNodeKind::Nop,
        None,
        Some(StepIdx::new(index.saturating_add(1))),
    )
}

#[test]
fn gate_7_rejects_expression_stack_mismatch_at_boundary() -> Result<(), Box<dyn std::error::Error>>
{
    let ops = vec![
        ExprOp::LoadSlot(SlotIdx::new(0)),
        ExprOp::LoadSlot(SlotIdx::new(1)),
        ExprOp::Eq,
    ];
    let expr = ExprProgram::try_from_ops(ops.into_boxed_slice())?;
    let parts = make_parts(
        vec![finish_node(0, 0)],
        2,
        0,
        vec![expr],
        Vec::new(),
        Vec::new(),
        &[],
    );

    let mut parts = parts;
    if let Some(e) = parts.expressions.get_mut(0) {
        e.max_stack = 1;
    }

    let result = validate(&parts);
    ensure!(matches!(
        result,
        Err(ValidationError::ExpressionStackMismatch { .. })
    ))?;
    Ok(())
}

#[test]
fn gate_7_accepts_empty_expressions() {
    let parts = make_parts(
        vec![finish_node(0, 0)],
        1,
        0,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        &[0],
    );
    let result = validate(&parts);
    assert!(
        result.is_ok(),
        "empty expressions should pass gate 7: {:?}",
        result
    );
}

#[test]
fn gate_7_accepts_single_slot_load() -> Result<(), Box<dyn std::error::Error>> {
    let ops = vec![ExprOp::LoadSlot(SlotIdx::new(0))];
    let expr = ExprProgram::try_from_ops(ops.into_boxed_slice())?;
    let parts = make_parts(
        vec![finish_node(0, 0)],
        1,
        0,
        vec![expr],
        Vec::new(),
        Vec::new(),
        &[0],
    );
    let result = validate(&parts);
    ensure!(result.is_ok(), "single slot load should pass: {:?}", result)?;
    Ok(())
}

#[test]
fn gate_8_accepts_accessor_path_at_max_depth() {
    let path: Vec<PathSegment> = (0u32..16)
        .map(|i| PathSegment::Field(SymbolId::new(i)))
        .collect();

    let accessor = AccessorProgram {
        root: SlotIdx::ZERO,
        path: path.into_boxed_slice(),
    };

    let parts = make_parts(
        vec![finish_node(0, 0)],
        1,
        16,
        Vec::new(),
        vec![accessor],
        Vec::new(),
        &[0],
    );

    let result = validate(&parts);
    assert!(
        result.is_ok(),
        "accessor at max depth should pass: {:?}",
        result
    );
}

#[test]
fn gate_8_rejects_accessor_root_out_of_bounds() {
    let accessor = AccessorProgram {
        root: SlotIdx::new(99),
        path: vec![PathSegment::Field(SymbolId::new(0))].into_boxed_slice(),
    };

    let parts = make_parts(
        vec![finish_node(0, 0)],
        1,
        1,
        Vec::new(),
        vec![accessor],
        Vec::new(),
        &[],
    );

    let result = validate(&parts);
    assert!(matches!(
        result,
        Err(ValidationError::AccessorSlotOutOfRange { .. })
    ));
}

#[test]
fn gate_8_rejects_accessor_symbol_out_of_bounds() {
    let accessor = AccessorProgram {
        root: SlotIdx::ZERO,
        path: vec![PathSegment::Field(SymbolId::new(99))].into_boxed_slice(),
    };

    let parts = make_parts(
        vec![finish_node(0, 0)],
        1,
        1,
        Vec::new(),
        vec![accessor],
        Vec::new(),
        &[],
    );

    let result = validate(&parts);
    assert!(matches!(
        result,
        Err(ValidationError::AccessorSymbolOutOfBounds { .. })
    ));
}

#[test]
fn gate_9_accepts_slot_reference_at_upper_bound() {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Nop,
        Some(SlotIdx::new(2)),
        None,
    );

    let parts = make_parts(vec![node], 3, 0, Vec::new(), Vec::new(), Vec::new(), &[2]);
    let result = validate(&parts);
    assert!(
        result.is_ok(),
        "slot at upper bound should pass: {:?}",
        result
    );
}

#[test]
fn gate_9_rejects_slot_reference_out_of_bounds() {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Nop,
        Some(SlotIdx::new(3)),
        None,
    );

    let parts = make_parts(vec![node], 2, 0, Vec::new(), Vec::new(), Vec::new(), &[]);
    let result = validate(&parts);
    assert!(matches!(
        result,
        Err(ValidationError::SlotReferenceOutOfRange { .. })
    ));
}

#[test]
fn gate_9_rejects_error_slot_reference_out_of_bounds() {
    let node = vb_core::workflow::node_with_handler(
        StepIdx::ZERO,
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
        StepIdx::ZERO,
        Some(SlotIdx::new(5)),
    );

    let parts = make_parts(vec![node], 1, 0, Vec::new(), Vec::new(), Vec::new(), &[]);
    let result = validate(&parts);
    assert!(matches!(
        result,
        Err(ValidationError::SlotReferenceOutOfRange { .. })
    ));
}

#[test]
fn gate_10_accepts_finish_node_with_valid_result() {
    let parts = make_parts(
        vec![finish_node(0, 0)],
        1,
        0,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        &[0],
    );
    let result = validate(&parts);
    assert!(
        result.is_ok(),
        "finish with valid slot should pass: {:?}",
        result
    );
}

#[test]
fn gate_13_accepts_linear_workflow_with_no_cycles() {
    let nodes = vec![nop_node(0), nop_node(1), finish_node(2, 0)];
    let parts = make_parts(nodes, 1, 0, Vec::new(), Vec::new(), Vec::new(), &[0]);
    let result = validate(&parts);
    assert!(result.is_ok(), "linear workflow should pass: {:?}", result);
}

#[test]
fn gate_14_accepts_single_slot_consistent_type() {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        None,
    );

    let parts = make_parts(
        vec![node],
        1,
        0,
        Vec::new(),
        Vec::new(),
        vec![ConstValue::I64(42)],
        &[],
    );
    let result = validate(&parts);
    assert!(
        result.is_ok(),
        "consistent slot type should pass: {:?}",
        result
    );
}

#[test]
fn gate_14_rejects_slot_written_with_mixed_types() {
    let node_a = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let node_b = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(1),
        },
        Some(SlotIdx::ZERO),
        None,
    );

    let parts = make_parts(
        vec![node_a, node_b],
        1,
        0,
        Vec::new(),
        Vec::new(),
        vec![ConstValue::I64(1), ConstValue::Bool(true)],
        &[],
    );

    let result = validate(&parts);
    assert!(matches!(
        result,
        Err(ValidationError::SlotTypeInconsistency { .. })
    ));
}

#[test]
fn validation_pipeline_selective_gate_disable() {
    let node = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Nop,
        Some(SlotIdx::new(99)),
        None,
    );
    let parts = make_parts(
        vec![
            vb_core::workflow::node(StepIdx::ZERO, CompiledNodeKind::Nop, None, None),
            node,
        ],
        1,
        0,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        &[],
    );

    let pipeline = ValidationPipeline {
        gate_09_slot_references: false,
        ..ValidationPipeline::all_gates()
    };
    let result = pipeline.validate(&parts);
    assert!(
        result.is_ok(),
        "with gate 9 disabled, OOB slot should pass: {:?}",
        result
    );
}

#[test]
fn validation_pipeline_all_gates_enabled() {
    let pipeline = ValidationPipeline::all_gates();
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
fn validation_pipeline_no_gates_disabled() {
    let pipeline = ValidationPipeline::no_gates();
    assert!(!pipeline.gate_07_expression_stack);
    assert!(!pipeline.gate_08_accessor_paths);
    assert!(!pipeline.gate_09_slot_references);
    assert!(!pipeline.gate_10_node_kind_specific);
    assert!(!pipeline.gate_11_loop_body_graph);
    assert!(!pipeline.gate_12_action_contracts);
    assert!(!pipeline.gate_13_no_slot_cycles);
    assert!(!pipeline.gate_14_slot_type_consistency);
    assert!(!pipeline.gate_15_determinism_proof);
}

#[test]
fn validation_pipeline_copy_is_independent() {
    let pipeline_a = ValidationPipeline::all_gates();
    let mut pipeline_b = pipeline_a;
    pipeline_b.gate_09_slot_references = false;

    assert!(pipeline_a.gate_09_slot_references);
    assert!(!pipeline_b.gate_09_slot_references);
}

#[test]
fn validation_pipeline_default_is_all_gates() {
    let default = ValidationPipeline::default();
    let all = ValidationPipeline::all_gates();
    assert_eq!(
        default.gate_07_expression_stack,
        all.gate_07_expression_stack
    );
    assert_eq!(default.gate_09_slot_references, all.gate_09_slot_references);
    assert_eq!(
        default.gate_15_determinism_proof,
        all.gate_15_determinism_proof
    );
}

#[test]
fn validation_error_duplicate_key_display() {
    let err = ValidationError::DuplicateKey;
    let msg = err.to_string();
    assert!(
        msg.contains("DUPLICATE_KEY"),
        "should contain DUPLICATE_KEY: {msg}"
    );
}

#[test]
fn validation_error_forbidden_yaml_feature_display() {
    let err = ValidationError::ForbiddenYamlFeature;
    let msg = err.to_string();
    assert!(
        msg.contains("FORBIDDEN_YAML_FEATURE"),
        "should contain FORBIDDEN_YAML_FEATURE: {msg}"
    );
}

#[test]
fn validation_error_missing_required_field_display() {
    let err = ValidationError::MissingRequiredField {
        field: String::from("name"),
    };
    let msg = err.to_string();
    assert!(msg.contains("name"), "should contain field name: {msg}");
}

#[test]
fn validation_error_type_mismatch_display() {
    let err = ValidationError::TypeMismatch {
        expected: String::from("i64"),
        found: String::from("bool"),
    };
    let msg = err.to_string();
    assert!(
        msg.contains("i64") && msg.contains("bool"),
        "should contain types: {msg}"
    );
}

#[test]
fn validation_error_slot_dependency_cycle_display() {
    let err = ValidationError::SlotDependencyCycle {
        slot: 3,
        chain: String::from("0→1→2→3"),
    };
    let msg = err.to_string();
    assert!(
        msg.contains("3") && msg.contains("0→1→2→3"),
        "should contain cycle info: {msg}"
    );
}

#[test]
fn validation_error_expression_stack_exceeded_display() {
    let err = ValidationError::ExpressionStackExceeded {
        declared: 5,
        limit: 4,
    };
    let msg = err.to_string();
    assert!(
        msg.contains("5") && msg.contains("4"),
        "should contain stack info: {msg}"
    );
}

#[test]
fn validation_error_action_contract_missing_display() {
    let err = ValidationError::ActionContractMissing {
        action_id: 7,
        node_index: 3,
    };
    let msg = err.to_string();
    assert!(
        msg.contains("7") && msg.contains("3"),
        "should contain action/node info: {msg}"
    );
}

#[test]
fn validation_error_non_deterministic_path_display() {
    let err = ValidationError::NonDeterministicPath {
        from_node: 2,
        to_node: 5,
    };
    let msg = err.to_string();
    assert!(
        msg.contains("2") && msg.contains("5"),
        "should contain node info: {msg}"
    );
}
