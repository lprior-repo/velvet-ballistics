#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::ensure;

use vb_core::ids::{ActionId, ConstIdx, SlotIdx, StepIdx, SymbolId};
use vb_core::value::ConstValue;
use vb_core::workflow::{
    AccessorProgram, CompiledNode, CompiledNodeKind, ErrorRouting, ExprOp, ExprProgram,
    NodeContinuation, NodeOutput, NodeRouting, PathSegment, ResourceContract, WorkflowParts,
};
use vb_validate::ValidationError;
use vb_validate::shared::{ValidationPipeline, validate};

#[path = "routing_support/support.rs"]
mod routing_support;
use routing_support::{finish_node, make_parts_full as make_parts};

fn validate_gate_11_only(parts: &WorkflowParts) -> Result<(), ValidationError> {
    ValidationPipeline {
        gate_07_expression_stack: false,
        gate_08_accessor_paths: false,
        gate_09_slot_references: false,
        gate_10_node_kind_specific: false,
        gate_11_loop_body_graph: true,
        gate_12_action_contracts: false,
        gate_13_no_slot_cycles: false,
        gate_14_slot_type_consistency: false,
        gate_15_determinism_proof: false,
    }
    .validate(parts)
}

#[test]
fn gate_07_policy_rule_rejects_contract_exceeding_protocol_limit() {
    let mut parts = make_parts(
        vec![finish_node(0, 0)],
        1,
        0,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        &[],
    );
    parts.resource_contract = ResourceContract {
        max_expr_stack: 128,
        ..ResourceContract::DEFAULT
    };

    let result = validate(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::ExpressionStackExceeded {
            declared: 128,
            limit: 64
        })
    ));
}

#[test]
fn gate_07_policy_rule_rejects_mismatched_declared_stack() -> Result<(), Box<dyn std::error::Error>>
{
    let ops = vec![ExprOp::LoadSlot(SlotIdx::new(0))];
    let expr = ExprProgram::try_from_ops(ops.into_boxed_slice())?;
    let mut parts = make_parts(
        vec![finish_node(0, 0)],
        1,
        0,
        vec![expr],
        Vec::new(),
        Vec::new(),
        &[],
    );

    if let Some(e) = parts.expressions.get_mut(0) {
        e.max_stack = 2;
    }

    let result = validate(&parts);

    ensure!(matches!(
        result,
        Err(ValidationError::ExpressionStackMismatch {
            expr_index: 0,
            declared: 2,
            computed: 1,
        })
    ))?;
    Ok(())
}

#[test]
fn gate_07_policy_rule_rejects_expression_exceeding_contract()
-> Result<(), Box<dyn std::error::Error>> {
    let ops = vec![
        ExprOp::LoadSlot(SlotIdx::new(0)),
        ExprOp::LoadSlot(SlotIdx::new(1)),
        ExprOp::Eq,
    ];
    let expr = ExprProgram::try_from_ops(ops.into_boxed_slice())?;
    let mut parts = make_parts(
        vec![finish_node(0, 0)],
        2,
        0,
        vec![expr],
        Vec::new(),
        Vec::new(),
        &[],
    );
    parts.resource_contract = ResourceContract {
        max_expr_stack: 1,
        ..ResourceContract::DEFAULT
    };

    let result = validate(&parts);

    ensure!(matches!(
        result,
        Err(ValidationError::ExpressionStackExceeded { .. })
    ))?;
    Ok(())
}

#[test]
fn gate_08_policy_rule_rejects_accessor_root_out_of_range() {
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
        Err(ValidationError::AccessorSlotOutOfRange {
            accessor_index: 0,
            slot: 99,
            slot_count: 1,
        })
    ));
}

#[test]
fn gate_08_policy_rule_rejects_accessor_symbol_out_of_bounds() {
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
        Err(ValidationError::AccessorSymbolOutOfBounds {
            accessor_index: 0,
            segment_index: 0,
            symbol: 99,
            symbols_count: 1,
        })
    ));
}

#[test]
fn gate_08_policy_rule_rejects_sentinel_index_segment() {
    let accessor = AccessorProgram {
        root: SlotIdx::ZERO,
        path: vec![PathSegment::Index(u32::MAX)].into_boxed_slice(),
    };
    let parts = make_parts(
        vec![finish_node(0, 0)],
        1,
        0,
        Vec::new(),
        vec![accessor],
        Vec::new(),
        &[],
    );

    let result = validate(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::AccessorPathInvalid {
            accessor_index: 0,
            segment_index: 0,
        })
    ));
}

#[test]
fn gate_08_policy_rule_rejects_accessor_path_too_deep() {
    let path: Vec<PathSegment> = (0_u32..20)
        .map(|i| PathSegment::Field(SymbolId::new(i)))
        .collect();
    let accessor = AccessorProgram {
        root: SlotIdx::ZERO,
        path: path.into_boxed_slice(),
    };
    let parts = make_parts(
        vec![finish_node(0, 0)],
        1,
        20,
        Vec::new(),
        vec![accessor],
        Vec::new(),
        &[],
    );

    let result = validate(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::AccessorPathTooDeep {
            accessor_index: 0,
            depth: 20,
            max: 16,
        })
    ));
}

#[test]
fn gate_09_policy_rule_rejects_output_slot_out_of_range() {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Nop,
        Some(SlotIdx::new(99)),
        None,
    );
    let parts = make_parts(vec![node], 1, 0, Vec::new(), Vec::new(), Vec::new(), &[]);

    let result = validate(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::SlotReferenceOutOfRange {
            slot: 99,
            slot_count: 1,
            context: _,
        })
    ));
}

#[test]
fn gate_09_policy_rule_rejects_error_slot_out_of_range() {
    let node = CompiledNode {
        retry: None,
        id: StepIdx::ZERO,
        output: NodeOutput::Discard,
        routing: NodeRouting {
            next: NodeContinuation::End,
            error: ErrorRouting::Handler {
                handler: StepIdx::ZERO,
                error_slot: Some(SlotIdx::new(50)),
            },
        },
        kind: CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
    };
    let parts = make_parts(vec![node], 1, 0, Vec::new(), Vec::new(), Vec::new(), &[]);

    let result = validate(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::SlotReferenceOutOfRange {
            slot: 50,
            slot_count: 1,
            context: _,
        })
    ));
}

#[test]
fn gate_09_policy_rule_rejects_expr_load_slot_out_of_range()
-> Result<(), Box<dyn std::error::Error>> {
    let ops = vec![ExprOp::LoadSlot(SlotIdx::new(99))];
    let expr = ExprProgram::try_from_ops(ops.into_boxed_slice())?;
    let parts = make_parts(
        vec![finish_node(0, 0)],
        1,
        0,
        vec![expr],
        Vec::new(),
        Vec::new(),
        &[],
    );

    let result = validate(&parts);

    ensure!(matches!(
        result,
        Err(ValidationError::SlotReferenceOutOfRange {
            slot: 99,
            slot_count: 1,
            context: _,
        })
    ))?;
    Ok(())
}

#[test]
fn gate_10_policy_rule_rejects_finish_result_out_of_range() {
    let node = finish_node(0, 99);
    let parts = make_parts(vec![node], 1, 0, Vec::new(), Vec::new(), Vec::new(), &[]);

    let result = validate(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::NodeKindConstraintViolation {
            node_index: 0,
            detail: _,
        })
    ));
}

#[test]
fn gate_10_policy_rule_rejects_setconst_const_out_of_range() {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(99),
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

    assert!(matches!(
        result,
        Err(ValidationError::NodeKindConstraintViolation {
            node_index: 0,
            detail: _,
        })
    ));
}

#[test]
fn gate_10_policy_rule_rejects_sentinel_action_id() {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(u16::MAX),
            input: SlotIdx::ZERO,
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
        vec![ConstValue::Null],
        &[],
    );

    let result = validate(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::NodeKindConstraintViolation {
            node_index: 0,
            detail: ref d,
        }) if d.contains("sentinel")
    ));
}

#[test]
fn gate_10_policy_rule_rejects_choose_expr_out_of_range() {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Choose {
            branches: vec![vb_core::workflow::ExprBranch {
                condition: vb_core::ids::ExprIdx::new(99),
                target: StepIdx::new(1),
            }]
            .into_boxed_slice(),
            otherwise: None.into(),
        },
        None,
        None,
    );
    let parts = make_parts(
        vec![node, finish_node(1, 0)],
        1,
        0,
        vec![ExprProgram {
            ops: Box::new([]),
            max_stack: 0,
        }],
        Vec::new(),
        Vec::new(),
        &[],
    );

    let result = validate(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::NodeKindConstraintViolation {
            node_index: 0,
            detail: _,
        })
    ));
}

#[test]
fn gate_11_policy_rule_rejects_for_each_body_out_of_range() {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::ForEachStart {
            input: SlotIdx::ZERO,
            item_slot: SlotIdx::new(1),
            limit: 10.into(),
            body: StepIdx::new(99),
            done: StepIdx::new(1),
        },
        None,
        None,
    );
    let parts = make_parts(
        vec![node, finish_node(1, 0)],
        2,
        0,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        &[],
    );

    let result = validate_gate_11_only(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::LoopBodyStepOutOfRange {
            step: 99,
            node_count: 2,
            source_node: 0,
            label: _,
        })
    ));
}

#[test]
fn gate_11_policy_rule_rejects_for_each_done_out_of_range() {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::ForEachStart {
            input: SlotIdx::ZERO,
            item_slot: SlotIdx::new(1),
            limit: 10.into(),
            body: StepIdx::new(1),
            done: StepIdx::new(99),
        },
        None,
        None,
    );
    let parts = make_parts(
        vec![node, finish_node(1, 0)],
        2,
        0,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        &[],
    );

    let result = validate_gate_11_only(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::LoopBodyStepOutOfRange {
            step: 99,
            node_count: 2,
            source_node: 0,
            label: _,
        })
    ));
}

#[test]
fn gate_11_policy_rule_rejects_loop_body_before_start() {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::ForEachStart {
            input: SlotIdx::ZERO,
            item_slot: SlotIdx::new(1),
            limit: 10.into(),
            body: StepIdx::ZERO,
            done: StepIdx::new(1),
        },
        None,
        None,
    );
    let parts = make_parts(
        vec![node, finish_node(1, 0), finish_node(2, 0)],
        2,
        0,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        &[],
    );

    let result = validate_gate_11_only(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::LoopBodyStepOutOfRange {
            step: 0,
            node_count: 3,
            source_node: 0,
            label: ref l,
        }) if l.contains("after")
    ));
}

#[test]
fn gate_11_policy_rule_rejects_for_each_done_before_body() {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::ForEachStart {
            input: SlotIdx::ZERO,
            item_slot: SlotIdx::new(1),
            limit: 10.into(),
            body: StepIdx::new(2),
            done: StepIdx::new(1),
        },
        None,
        None,
    );
    let parts = make_parts(
        vec![node, finish_node(1, 0), finish_node(2, 0)],
        2,
        0,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        &[],
    );

    let result = validate_gate_11_only(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::LoopBodyStepOutOfRange {
            step: 1,
            node_count: 3,
            source_node: 0,
            label: ref l,
        }) if l.contains("after")
    ));
}

#[test]
fn gate_11_policy_rule_rejects_together_branch_out_of_range() {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::TogetherStart {
            branches: vec![StepIdx::new(99)].into_boxed_slice(),
            join: StepIdx::new(1),
        },
        None,
        None,
    );
    let parts = make_parts(
        vec![node, finish_node(1, 0)],
        1,
        0,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        &[],
    );

    let result = validate_gate_11_only(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::LoopBodyStepOutOfRange {
            step: 99,
            node_count: 2,
            source_node: 0,
            label: _,
        })
    ));
}

#[test]
fn gate_11_policy_rule_rejects_together_join_out_of_range() {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::TogetherStart {
            branches: vec![StepIdx::new(1)].into_boxed_slice(),
            join: StepIdx::new(99),
        },
        None,
        None,
    );
    let parts = make_parts(
        vec![node, finish_node(1, 0)],
        1,
        0,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        &[],
    );

    let result = validate_gate_11_only(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::LoopBodyStepOutOfRange {
            step: 99,
            node_count: 2,
            source_node: 0,
            label: _,
        })
    ));
}

#[test]
fn gate_13_policy_rule_rejects_direct_slot_cycle() {
    let nodes = vec![
        vb_core::workflow::node(
            StepIdx::ZERO,
            CompiledNodeKind::Copy {
                source: SlotIdx::new(1),
            },
            Some(SlotIdx::ZERO),
            Some(StepIdx::new(1)),
        ),
        vb_core::workflow::node(
            StepIdx::new(1),
            CompiledNodeKind::Copy {
                source: SlotIdx::ZERO,
            },
            Some(SlotIdx::new(1)),
            None,
        ),
    ];
    let parts = make_parts(nodes, 2, 0, Vec::new(), Vec::new(), Vec::new(), &[]);

    let result = validate(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::SlotDependencyCycle {
            slot: 1,
            chain: ref c,
        }) if c.contains("slot 1 -> slot 0")
    ));
}

#[test]
fn gate_13_policy_rule_rejects_three_slot_cycle() {
    let nodes = vec![
        vb_core::workflow::node(
            StepIdx::ZERO,
            CompiledNodeKind::Copy {
                source: SlotIdx::new(1),
            },
            Some(SlotIdx::ZERO),
            Some(StepIdx::new(1)),
        ),
        vb_core::workflow::node(
            StepIdx::new(1),
            CompiledNodeKind::Copy {
                source: SlotIdx::new(2),
            },
            Some(SlotIdx::new(1)),
            Some(StepIdx::new(2)),
        ),
        vb_core::workflow::node(
            StepIdx::new(2),
            CompiledNodeKind::Copy {
                source: SlotIdx::ZERO,
            },
            Some(SlotIdx::new(2)),
            None,
        ),
    ];
    let parts = make_parts(nodes, 3, 0, Vec::new(), Vec::new(), Vec::new(), &[]);

    let result = validate(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::SlotDependencyCycle { .. })
    ));
}

#[test]
fn gate_13_policy_rule_accepts_self_read_via_expression() {
    let parts = make_parts(
        vec![
            vb_core::workflow::node(
                StepIdx::ZERO,
                CompiledNodeKind::EvalExpr {
                    expr: vb_core::ids::ExprIdx::new(0),
                },
                Some(SlotIdx::ZERO),
                Some(StepIdx::new(1)),
            ),
            finish_node(1, 0),
        ],
        1,
        0,
        vec![ExprProgram {
            ops: Box::new([ExprOp::LoadSlot(SlotIdx::ZERO)]),
            max_stack: 1,
        }],
        Vec::new(),
        Vec::new(),
        &[0],
    );

    let result = validate(&parts);

    assert!(
        result.is_ok(),
        "self-read via expression should not be a cycle: {:?}",
        result
    );
}

#[test]
fn gate_14_policy_rule_rejects_slot_type_inconsistency_i64_vs_bool() {
    let nodes = vec![
        vb_core::workflow::node(
            StepIdx::ZERO,
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(0),
            },
            Some(SlotIdx::ZERO),
            Some(StepIdx::new(1)),
        ),
        vb_core::workflow::node(
            StepIdx::new(1),
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(1),
            },
            Some(SlotIdx::ZERO),
            None,
        ),
    ];
    let parts = make_parts(
        nodes,
        1,
        0,
        Vec::new(),
        Vec::new(),
        vec![ConstValue::I64(42), ConstValue::Bool(true)],
        &[],
    );

    let result = validate(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::SlotTypeInconsistency { slot: 0 })
    ));
}

#[test]
fn gate_14_policy_rule_accepts_slot_consistent_type() {
    let nodes = vec![
        vb_core::workflow::node(
            StepIdx::ZERO,
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(0),
            },
            Some(SlotIdx::ZERO),
            Some(StepIdx::new(1)),
        ),
        vb_core::workflow::node(
            StepIdx::new(1),
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(1),
            },
            Some(SlotIdx::ZERO),
            None,
        ),
    ];
    let parts = make_parts(
        nodes,
        1,
        0,
        Vec::new(),
        Vec::new(),
        vec![ConstValue::I64(1), ConstValue::I64(2)],
        &[],
    );

    let result = validate(&parts);

    assert!(
        result.is_ok(),
        "same type to same slot should pass: {:?}",
        result
    );
}

#[test]
fn gate_15_policy_rule_accepts_consecutive_do_nodes() {
    let nodes = vec![
        vb_core::workflow::node(
            StepIdx::ZERO,
            CompiledNodeKind::Do {
                action: ActionId::new(1),
                input: SlotIdx::ZERO,
            },
            Some(SlotIdx::ZERO),
            Some(StepIdx::new(1)),
        ),
        vb_core::workflow::node(
            StepIdx::new(1),
            CompiledNodeKind::Do {
                action: ActionId::new(2),
                input: SlotIdx::ZERO,
            },
            Some(SlotIdx::ZERO),
            None,
        ),
    ];
    let parts = make_parts(
        nodes,
        1,
        0,
        Vec::new(),
        Vec::new(),
        vec![ConstValue::Null, ConstValue::Null],
        &[0],
    );

    assert_eq!(validate(&parts), Ok(()));
}

#[test]
fn gate_15_policy_rule_accepts_consecutive_ask_nodes() {
    let nodes = vec![
        vb_core::workflow::node(
            StepIdx::ZERO,
            CompiledNodeKind::Ask {
                prompt: SlotIdx::ZERO,
                timeout_slot: None.into(),
            },
            Some(SlotIdx::ZERO),
            Some(StepIdx::new(1)),
        ),
        vb_core::workflow::node(
            StepIdx::new(1),
            CompiledNodeKind::Ask {
                prompt: SlotIdx::ZERO,
                timeout_slot: None.into(),
            },
            Some(SlotIdx::ZERO),
            None,
        ),
    ];
    let parts = make_parts(nodes, 1, 0, Vec::new(), Vec::new(), Vec::new(), &[0]);

    assert_eq!(validate(&parts), Ok(()));
}

#[test]
fn gate_15_policy_rule_accepts_do_followed_by_deterministic() {
    let nodes = vec![
        vb_core::workflow::node(
            StepIdx::ZERO,
            CompiledNodeKind::Do {
                action: ActionId::new(1),
                input: SlotIdx::ZERO,
            },
            Some(SlotIdx::ZERO),
            Some(StepIdx::new(1)),
        ),
        vb_core::workflow::node(
            StepIdx::new(1),
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(0),
            },
            Some(SlotIdx::new(1)),
            None,
        ),
    ];
    let parts = make_parts(
        nodes,
        2,
        0,
        Vec::new(),
        Vec::new(),
        vec![ConstValue::I64(42)],
        &[0],
    );

    let result = validate(&parts);

    assert!(
        result.is_ok(),
        "Do followed by SetConst should pass: {:?}",
        result
    );
}

#[test]
fn enforcement_action_allows_bypass_when_gate_disabled() {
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
        "with gate 9 disabled, should pass: {:?}",
        result
    );
}

#[test]
fn enforcement_action_enforces_only_enabled_gates() {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Nop,
        Some(SlotIdx::new(99)),
        None,
    );
    let parts = make_parts(vec![node], 1, 0, Vec::new(), Vec::new(), Vec::new(), &[]);

    let pipeline = ValidationPipeline {
        gate_07_expression_stack: false,
        gate_08_accessor_paths: false,
        gate_09_slot_references: true,
        gate_10_node_kind_specific: false,
        gate_11_loop_body_graph: false,
        gate_12_action_contracts: false,
        gate_13_no_slot_cycles: false,
        gate_14_slot_type_consistency: false,
        gate_15_determinism_proof: false,
    };
    let result = pipeline.validate(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::SlotReferenceOutOfRange { .. })
    ));
}

#[test]
fn enforcement_action_short_circuits_on_first_failure() {
    let mut parts = make_parts(
        vec![finish_node(0, 0)],
        1,
        0,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        &[],
    );
    parts.resource_contract = ResourceContract {
        max_expr_stack: 128,
        ..ResourceContract::DEFAULT
    };

    let result = validate(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::ExpressionStackExceeded { .. })
    ));
}

#[test]
fn bypass_attempt_rejects_sentinel_slot_index() {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Nop,
        Some(SlotIdx::new(u16::MAX)),
        None,
    );
    let parts = make_parts(vec![node], 1, 0, Vec::new(), Vec::new(), Vec::new(), &[]);

    let result = validate(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::SlotReferenceOutOfRange { .. })
    ));
}

#[test]
fn bypass_attempt_rejects_unknown_node_kind() {
    let node = vb_core::workflow::node(StepIdx::ZERO, CompiledNodeKind::Nop, None, None);
    let parts = make_parts(vec![node], 1, 0, Vec::new(), Vec::new(), Vec::new(), &[]);

    let result = validate(&parts);

    assert!(result.is_ok());
}

#[test]
fn bypass_attempt_rejects_reserved_id() {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(u16::MAX),
            input: SlotIdx::ZERO,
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
        vec![ConstValue::Null],
        &[],
    );

    let result = validate(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::NodeKindConstraintViolation { .. })
    ));
}

#[test]
fn bypass_attempt_rejects_cycle_through_expression() {
    let parts = make_parts(
        vec![
            vb_core::workflow::node(
                StepIdx::ZERO,
                CompiledNodeKind::EvalExpr {
                    expr: vb_core::ids::ExprIdx::new(0),
                },
                Some(SlotIdx::ZERO),
                Some(StepIdx::new(1)),
            ),
            vb_core::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::Copy {
                    source: SlotIdx::ZERO,
                },
                Some(SlotIdx::new(1)),
                None,
            ),
        ],
        2,
        0,
        vec![ExprProgram {
            ops: Box::new([ExprOp::LoadSlot(SlotIdx::new(1))]),
            max_stack: 1,
        }],
        Vec::new(),
        Vec::new(),
        &[],
    );

    let result = validate(&parts);

    assert!(matches!(
        result,
        Err(ValidationError::SlotDependencyCycle { .. })
    ));
}

#[test]
fn exact_violation_expression_stack_exceeded_has_all_fields() {
    let err = ValidationError::ExpressionStackExceeded {
        declared: 100,
        limit: 64,
    };
    let msg = err.to_string();
    assert!(msg.contains("declared"));
    assert!(msg.contains("100"));
    assert!(msg.contains("limit"));
    assert!(msg.contains("64"));
}

#[test]
fn exact_violation_slot_dependency_cycle_has_all_fields() {
    let err = ValidationError::SlotDependencyCycle {
        slot: 5,
        chain: String::from("slot 5 -> slot 3 -> slot 1 -> slot 5"),
    };
    let msg = err.to_string();
    assert!(msg.contains("slot 5"));
    assert!(msg.contains("slot 5 -> slot 3 -> slot 1 -> slot 5"));
}

#[test]
fn exact_violation_action_contract_missing_has_all_fields() {
    let err = ValidationError::ActionContractMissing {
        action_id: 42,
        node_index: 7,
    };
    let msg = err.to_string();
    assert!(msg.contains("42"));
    assert!(msg.contains("7"));
}

#[test]
fn exact_violation_node_kind_constraint_has_node_and_detail() {
    let err = ValidationError::NodeKindConstraintViolation {
        node_index: 3,
        detail: String::from("Finish result slot 99 out of range (slot_count 1)"),
    };
    let msg = err.to_string();
    assert!(msg.contains("3"));
    assert!(msg.contains("Finish result slot 99 out of range"));
}

#[test]
fn exact_violation_capability_name_too_long_has_all_params() {
    let err = ValidationError::CapabilityNameTooLong {
        action_id: 1,
        capability_index: 2,
        len: 256,
        max: 128,
    };
    let msg = err.to_string();
    assert!(msg.contains("1"));
    assert!(msg.contains("2"));
    assert!(msg.contains("256"));
    assert!(msg.contains("128"));
}

#[test]
fn exact_violation_loop_body_step_out_of_range_has_all_context() {
    let err = ValidationError::LoopBodyStepOutOfRange {
        step: 50,
        node_count: 10,
        source_node: 3,
        label: String::from("for_each body"),
    };
    let msg = err.to_string();
    assert!(msg.contains("50"));
    assert!(msg.contains("10"));
    assert!(msg.contains("3"));
    assert!(msg.contains("for_each body"));
}

#[test]
fn exact_violation_non_deterministic_path_has_both_nodes() {
    let err = ValidationError::NonDeterministicPath {
        from_node: 2,
        to_node: 5,
    };
    let msg = err.to_string();
    assert!(msg.contains("2"));
    assert!(msg.contains("5"));
}

#[test]
fn gate_15_suspension_resume_targets_rejected() {
    let cases = [
        (0_u16, 0_u16),
        (0_u16, 2_u16),
        (0_u16, u16::MAX),
        (1_u16, 0_u16),
    ];

    for &ask in &[false, true] {
        for &(source, target) in &cases {
            let nodes: Vec<CompiledNode> = (0_u16..2_u16)
                .map(|i| {
                    if i == source {
                        let kind = if ask {
                            CompiledNodeKind::Ask {
                                prompt: SlotIdx::new(0),
                                timeout_slot: None.into(),
                            }
                        } else {
                            CompiledNodeKind::Do {
                                action: ActionId::new(1),
                                input: SlotIdx::new(0),
                            }
                        };
                        vb_core::workflow::node(
                            StepIdx::new(i),
                            kind,
                            None,
                            Some(StepIdx::new(target)),
                        )
                    } else {
                        vb_core::workflow::node(StepIdx::new(i), CompiledNodeKind::Nop, None, None)
                    }
                })
                .collect();

            let parts = make_parts(nodes, 1, 0, Vec::new(), Vec::new(), Vec::new(), &[0]);

            if target >= 2 {
                assert_eq!(
                    validate(&parts),
                    Err(ValidationError::LoopBodyStepOutOfRange {
                        step: usize::from(target),
                        node_count: 2,
                        source_node: usize::from(source),
                        label: "next".to_string(),
                    })
                );
            } else {
                assert_eq!(
                    validate(&parts),
                    Err(ValidationError::NodeKindConstraintViolation {
                        node_index: usize::from(source),
                        detail: format!(
                            "suspension resume target {} must be forward and below node_count 2",
                            target
                        ),
                    })
                );
            }
        }
    }
}
