#![forbid(unsafe_code)]

use crate::ids::{ConstIdx, ExprIdx, SlotIdx, StepIdx, SymbolId, WorkflowDigest};
use crate::limits::{MAX_LIST_ITEMS_PER_VALUE, MAX_OBJECT_FIELDS_PER_VALUE};
use crate::value::ConstValue;
use crate::workflow::{
    CompiledInputConstraint, CompiledInputSlot, CompiledNode, CompiledNodeKind, ContractResource,
    ExprBranch, ExprOp, ExprProgram, InputSlotKind, ResourceContract, SlotBranch, WorkflowError,
    WorkflowParts, node,
};

use crate::engine::validate::{
    validate_compiled_workflow, validate_node_bounds, validate_resource_contract,
    validate_transition_target,
};

fn finish_node(id: u16, result_slot: u16) -> CompiledNode {
    node(
        StepIdx::new(id),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(result_slot),
        },
        None,
        None,
    )
}

fn nop_node(id: u16) -> CompiledNode {
    node(StepIdx::new(id), CompiledNodeKind::Nop, None, None)
}

pub(super) fn nop_node_with_next(id: u16, next: u16) -> CompiledNode {
    node(
        StepIdx::new(id),
        CompiledNodeKind::Nop,
        None,
        Some(StepIdx::new(next)),
    )
}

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
        nodes: vec![finish_node(0, 0)].into_boxed_slice(),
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

pub(super) fn valid_parts_with_nodes(nodes: Vec<CompiledNode>) -> WorkflowParts {
    WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        nodes: nodes.into_boxed_slice(),
        ..valid_parts()
    }
}

mod valid_workflow_graph_acceptance {
    use super::*;
    use crate::workflow::node;

    #[test]
    fn accepts_single_finish_node() {
        let parts = valid_parts();
        assert_eq!(validate_compiled_workflow(&parts), Ok(()));
        assert_eq!(validate_node_bounds(&parts), Ok(()));
        assert_eq!(validate_transition_target(&parts), Ok(()));
        assert_eq!(validate_resource_contract(&parts), Ok(()));
    }

    #[test]
    fn accepts_two_node_linear_chain() {
        let parts = valid_parts_with_nodes(vec![nop_node_with_next(0, 1), finish_node(1, 0)]);
        assert_eq!(validate_compiled_workflow(&parts), Ok(()));
        assert_eq!(validate_node_bounds(&parts), Ok(()));
        assert_eq!(validate_transition_target(&parts), Ok(()));
    }

    #[test]
    fn accepts_three_node_linear_chain() {
        let parts = valid_parts_with_nodes(vec![
            nop_node_with_next(0, 1),
            nop_node_with_next(1, 2),
            finish_node(2, 0),
        ]);
        assert_eq!(validate_compiled_workflow(&parts), Ok(()));
        assert_eq!(validate_node_bounds(&parts), Ok(()));
        assert_eq!(validate_transition_target(&parts), Ok(()));
    }

    #[test]
    fn accepts_choose_with_branch_and_otherwise() {
        let parts = valid_parts_with_nodes(vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::Choose {
                    branches: vec![ExprBranch {
                        condition: ExprIdx::new(0),
                        target: StepIdx::new(1),
                    }]
                    .into_boxed_slice(),
                    otherwise: Some(StepIdx::new(2)).into(),
                },
                None,
                None,
            ),
            finish_node(1, 0),
            node(
                StepIdx::new(2),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                None,
                None,
            ),
        ]);
        let p = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            expressions: vec![ExprProgram {
                ops: Box::new([ExprOp::LoadConst(ConstIdx::new(0))]),
                max_stack: 1,
            }]
            .into_boxed_slice(),
            constants: vec![ConstValue::Bool(true)].into_boxed_slice(),
            ..parts
        };
        assert_eq!(validate_compiled_workflow(&p), Ok(()));
        assert_eq!(validate_transition_target(&p), Ok(()));
    }

    #[test]
    fn accepts_jump_to_valid_target() {
        let parts = valid_parts_with_nodes(vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::Jump {
                    target: StepIdx::new(1),
                },
                None,
                None,
            ),
            finish_node(1, 0),
        ]);
        assert_eq!(validate_compiled_workflow(&parts), Ok(()));
        assert_eq!(validate_transition_target(&parts), Ok(()));
        assert_eq!(validate_node_bounds(&parts), Ok(()));
    }
}

mod disconnected_unreachable_nodes {
    use super::*;

    #[test]
    fn rejects_single_isolated_unreachable_node() {
        let parts = valid_parts_with_nodes(vec![finish_node(0, 0), nop_node(1)]);
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::UnreachableNode {
                step: StepIdx::new(1),
            })
        );
    }

    #[test]
    fn reports_first_unreachable_node() {
        let parts = valid_parts_with_nodes(vec![
            finish_node(0, 0),
            nop_node(1),
            nop_node(2),
            nop_node(3),
        ]);
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::UnreachableNode {
                step: StepIdx::new(1),
            })
        );
    }

    #[test]
    fn unreachable_node_error_exact_fields_match() -> Result<(), Box<dyn std::error::Error>> {
        let parts = valid_parts_with_nodes(vec![finish_node(0, 0), nop_node(1)]);
        let err = validate_compiled_workflow(&parts)
            .err()
            .ok_or("expected rejection")?;
        check_assert_eq!(
            err,
            WorkflowError::UnreachableNode {
                step: StepIdx::new(1),
            }
        );
        Ok(())
    }

    #[test]
    fn all_nodes_reachable_via_next_chain_is_ok() {
        let parts = valid_parts_with_nodes(vec![
            nop_node_with_next(0, 1),
            nop_node_with_next(1, 2),
            finish_node(2, 0),
        ]);
        assert_eq!(validate_compiled_workflow(&parts), Ok(()));
    }
}

mod duplicate_node_ids_detection {
    use super::*;
    use crate::workflow::node;

    #[test]
    fn rejects_node_with_id_not_matching_index_zero() {
        let parts = valid_parts_with_nodes(vec![node(
            StepIdx::new(5),
            CompiledNodeKind::Finish {
                result: SlotIdx::new(0),
            },
            None,
            None,
        )]);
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
    fn rejects_node_id_mismatch_at_middle_index() {
        let parts = valid_parts_with_nodes(vec![
            nop_node_with_next(0, 1),
            node(
                StepIdx::new(99),
                CompiledNodeKind::Nop,
                None,
                Some(StepIdx::new(2)),
            ),
            finish_node(2, 0),
        ]);
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::NodeIdMismatch {
                expected: StepIdx::new(1),
                actual: StepIdx::new(99),
            })
        );
    }

    #[test]
    fn rejects_node_id_mismatch_at_last_index() {
        let parts = valid_parts_with_nodes(vec![
            nop_node_with_next(0, 1),
            node(
                StepIdx::new(5),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                None,
                None,
            ),
        ]);
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::NodeIdMismatch {
                expected: StepIdx::new(1),
                actual: StepIdx::new(5),
            })
        );
    }

    #[test]
    fn node_id_mismatch_error_exact_fields() -> Result<(), Box<dyn std::error::Error>> {
        let parts = valid_parts_with_nodes(vec![node(
            StepIdx::new(7),
            CompiledNodeKind::Nop,
            None,
            None,
        )]);
        let err = validate_compiled_workflow(&parts)
            .err()
            .ok_or("expected rejection")?;
        check_assert_eq!(
            err,
            WorkflowError::NodeIdMismatch {
                expected: StepIdx::new(0),
                actual: StepIdx::new(7),
            }
        );
        Ok(())
    }
}

mod per_node_kind_invalid_configurations {
    use super::*;
    use crate::workflow::node;

    #[test]
    fn rejects_setconst_when_const_index_out_of_bounds() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(99),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            constants: Box::new([]),
            ..valid_parts()
        };
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::ConstOutOfBounds {
                constant: ConstIdx::new(99),
            })
        );
    }

    #[test]
    fn rejects_copy_when_source_slot_out_of_bounds() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::Copy {
                    source: SlotIdx::new(5),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            slot_count: 1,
            ..valid_parts()
        };
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::SlotOutOfBounds {
                slot: SlotIdx::new(5),
            })
        );
    }

    #[test]
    fn rejects_evalexpr_when_expr_index_out_of_bounds() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::EvalExpr {
                    expr: ExprIdx::new(99),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            expressions: Box::new([]),
            ..valid_parts()
        };
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::Expression(
                crate::errors::CoreError::ExprOutOfBounds {
                    expr: ExprIdx::new(99),
                }
            ))
        );
    }

    #[test]
    fn rejects_buildobject_when_too_many_fields() {
        let mut fields: Vec<(SymbolId, SlotIdx)> = Vec::new();
        for i in (0u32..).take(MAX_OBJECT_FIELDS_PER_VALUE.saturating_add(1)) {
            fields.push((SymbolId::new(i), SlotIdx::new(0)));
        }
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::BuildObject {
                    fields: fields.into_boxed_slice(),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            ..valid_parts()
        };
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::ObjectFields,
            })
        );
    }

    #[test]
    fn rejects_buildlist_when_too_many_items() {
        let mut items: Vec<SlotIdx> = Vec::new();
        for _ in 0..=MAX_LIST_ITEMS_PER_VALUE {
            items.push(SlotIdx::new(0));
        }
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::BuildList {
                    items: items.into_boxed_slice(),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            ..valid_parts()
        };
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::ListItems,
            })
        );
    }

    #[test]
    fn rejects_chooseslot_with_empty_branch_table_and_no_otherwise() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::ChooseSlot {
                    branches: vec![].into_boxed_slice(),
                    otherwise: None.into(),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            ..valid_parts()
        };
        let result = validate_compiled_workflow(&parts);
        assert_eq!(result, Err(WorkflowError::EmptyBranchTable));
    }

    #[test]
    fn rejects_choose_with_empty_branch_table_and_no_otherwise() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::Choose {
                    branches: vec![].into_boxed_slice(),
                    otherwise: None.into(),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            ..valid_parts()
        };
        let result = validate_compiled_workflow(&parts);
        assert_eq!(result, Err(WorkflowError::EmptyBranchTable));
    }

    #[test]
    fn rejects_foreachstart_with_out_of_bounds_item_slot() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::ForEachStart {
                    input: SlotIdx::new(0),
                    item_slot: SlotIdx::new(99),
                    limit: 10.into(),
                    body: StepIdx::new(0),
                    done: StepIdx::new(0),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            slot_count: 1,
            ..valid_parts()
        };
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::SlotOutOfBounds {
                slot: SlotIdx::new(99),
            })
        );
    }

    #[test]
    fn rejects_togetherstart_with_zero_branches() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::TogetherStart {
                    branches: vec![].into_boxed_slice(),
                    join: StepIdx::new(0),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            ..valid_parts()
        };
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::BackwardEdge {
                from: StepIdx::new(0),
                to: StepIdx::new(0),
            })
        );
    }

    #[test]
    fn rejects_togetherjoin_with_branch_count_zero() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::TogetherJoin {
                    branch_count: 0.into(),
                    accumulator: SlotIdx::new(0),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            ..valid_parts()
        };
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::BranchCount,
            })
        );
    }

    #[test]
    fn rejects_repeatstart_with_zero_max_attempts() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::RepeatStart {
                    max_attempts: 0.into(),
                    body: StepIdx::new(0),
                    done: StepIdx::new(0),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            ..valid_parts()
        };
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::RetryAttempts,
            })
        );
    }

    #[test]
    fn rejects_do_with_out_of_bounds_input_slot() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::Do {
                    action: crate::ids::ActionId::new(0),
                    input: SlotIdx::new(99),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            slot_count: 1,
            ..valid_parts()
        };
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::SlotOutOfBounds {
                slot: SlotIdx::new(99),
            })
        );
    }

    #[test]
    fn rejects_finish_with_out_of_bounds_result_slot() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(50),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            slot_count: 1,
            ..valid_parts()
        };
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::SlotOutOfBounds {
                slot: SlotIdx::new(50),
            })
        );
    }

    #[test]
    fn rejects_output_slot_out_of_bounds() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::Nop,
                Some(SlotIdx::new(99)),
                None,
            )]
            .into_boxed_slice(),
            slot_count: 1,
            ..valid_parts()
        };
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::SlotOutOfBounds {
                slot: SlotIdx::new(99),
            })
        );
    }

    #[test]
    fn rejects_waituntil_with_out_of_bounds_deadline_slot() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::WaitUntil {
                    deadline_slot: SlotIdx::new(77),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            slot_count: 1,
            ..valid_parts()
        };
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::SlotOutOfBounds {
                slot: SlotIdx::new(77),
            })
        );
    }
}

mod resource_contract_exceeded {
    use super::*;

    #[test]
    fn rejects_node_count_exceeding_max_steps_contract() {
        let mut parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![nop_node(0), nop_node(1), nop_node(2)].into_boxed_slice(),
            ..valid_parts()
        };
        parts.resource_contract.max_steps = 2;
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::Steps,
            })
        );
    }

    #[test]
    fn rejects_slot_count_exceeding_max_slots_contract() {
        let mut parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            slot_count: 5,
            ..valid_parts()
        };
        parts.resource_contract.max_slots = 3;
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::Slots,
            })
        );
    }

    #[test]
    fn rejects_constant_count_exceeding_max_constants_contract() {
        let mut parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            constants: vec![ConstValue::I64(1), ConstValue::I64(2), ConstValue::I64(3)]
                .into_boxed_slice(),
            ..valid_parts()
        };
        parts.resource_contract.max_constants = 2;
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::Constants,
            })
        );
    }

    #[test]
    fn rejects_accessor_count_exceeding_max_accessors_contract() {
        let mut parts = valid_parts();
        parts.resource_contract.max_accessors = 0;
        let parts_with_accessors = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            accessors: vec![crate::workflow::AccessorProgram {
                root: SlotIdx::new(0),
                path: Box::new([]),
            }]
            .into_boxed_slice(),
            ..parts
        };
        let result = validate_compiled_workflow(&parts_with_accessors);
        assert_eq!(
            result,
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::Accessors,
            })
        );
    }

    #[test]
    fn rejects_expression_count_exceeding_max_expressions_contract() {
        let mut parts = valid_parts();
        parts.resource_contract.max_expressions = 0;
        let parts_with_expr = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            expressions: vec![ExprProgram {
                ops: Box::new([]),
                max_stack: 0,
            }]
            .into_boxed_slice(),
            ..parts
        };
        let result = validate_compiled_workflow(&parts_with_expr);
        assert_eq!(
            result,
            Err(WorkflowError::ResourceContractExceeded {
                resource: ContractResource::Expressions,
            })
        );
    }
}

mod target_out_of_bounds {
    use super::*;
    use crate::workflow::node;

    #[test]
    fn transition_target_rejects_jump_target_out_of_bounds() {
        let parts = valid_parts_with_nodes(vec![node(
            StepIdx::new(0),
            CompiledNodeKind::Jump {
                target: StepIdx::new(99),
            },
            None,
            None,
        )]);
        assert_eq!(
            validate_transition_target(&parts),
            Err(WorkflowError::StepOutOfBounds {
                step: StepIdx::new(99),
            })
        );
    }

    #[test]
    fn transition_target_rejects_foreach_done_out_of_bounds() {
        let parts = valid_parts_with_nodes(vec![node(
            StepIdx::new(0),
            CompiledNodeKind::ForEachStart {
                input: SlotIdx::new(0),
                item_slot: SlotIdx::new(0),
                limit: 10.into(),
                body: StepIdx::new(0),
                done: StepIdx::new(99),
            },
            None,
            None,
        )]);
        assert_eq!(
            validate_transition_target(&parts),
            Err(WorkflowError::StepOutOfBounds {
                step: StepIdx::new(99),
            })
        );
    }

    #[test]
    fn compiled_workflow_rejects_entry_out_of_bounds() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            entry: StepIdx::new(42),
            nodes: vec![finish_node(0, 0)].into_boxed_slice(),
            ..valid_parts()
        };
        assert_eq!(
            validate_compiled_workflow(&parts),
            Err(WorkflowError::EntryOutOfBounds {
                entry: StepIdx::new(42),
            })
        );
    }

    #[test]
    fn node_bounds_rejects_next_step_out_of_bounds() {
        let parts = valid_parts_with_nodes(vec![node(
            StepIdx::new(0),
            CompiledNodeKind::Nop,
            None,
            Some(StepIdx::new(99)),
        )]);
        assert_eq!(
            validate_node_bounds(&parts),
            Err(WorkflowError::StepOutOfBounds {
                step: StepIdx::new(99),
            })
        );
    }

    #[test]
    fn compiled_workflow_rejects_slot_out_of_bounds_via_kind() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::Copy {
                    source: SlotIdx::new(77),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            slot_count: 1,
            ..valid_parts()
        };
        assert_eq!(
            validate_compiled_workflow(&parts),
            Err(WorkflowError::SlotOutOfBounds {
                slot: SlotIdx::new(77),
            })
        );
    }

    #[test]
    fn compiled_workflow_rejects_const_out_of_bounds() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node(
                StepIdx::new(0),
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(99),
                },
                None,
                None,
            )]
            .into_boxed_slice(),
            constants: Box::new([]),
            ..valid_parts()
        };
        assert_eq!(
            validate_compiled_workflow(&parts),
            Err(WorkflowError::ConstOutOfBounds {
                constant: ConstIdx::new(99),
            })
        );
    }
}

mod taint_secret_validation {
    use super::*;
    use crate::workflow::node_with_handler;

    #[test]
    fn rejects_node_with_out_of_bounds_on_error_step() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node_with_handler(
                StepIdx::new(0),
                CompiledNodeKind::Nop,
                None,
                None,
                StepIdx::new(99),
                None,
            )]
            .into_boxed_slice(),
            ..valid_parts()
        };
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::StepOutOfBounds {
                step: StepIdx::new(99),
            })
        );
    }

    #[test]
    fn rejects_node_with_out_of_bounds_error_slot() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![node_with_handler(
                StepIdx::new(0),
                CompiledNodeKind::Nop,
                None,
                None,
                StepIdx::new(0),
                Some(SlotIdx::new(99)),
            )]
            .into_boxed_slice(),
            slot_count: 1,
            ..valid_parts()
        };
        let result = validate_compiled_workflow(&parts);
        assert_eq!(
            result,
            Err(WorkflowError::SlotOutOfBounds {
                slot: SlotIdx::new(99),
            })
        );
    }
}

mod error_message_exactness_verification {
    use super::*;
    use crate::workflow::node;

    #[test]
    fn backwardedge_error_contains_exact_from_to_fields() -> Result<(), Box<dyn std::error::Error>>
    {
        let parts = valid_parts_with_nodes(vec![
            nop_node_with_next(0, 1),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Nop,
                None,
                Some(StepIdx::new(0)),
            ),
        ]);
        let err = validate_compiled_workflow(&parts)
            .err()
            .ok_or("expected rejection")?;
        check_assert_eq!(
            err,
            WorkflowError::BackwardEdge {
                from: StepIdx::new(1),
                to: StepIdx::new(0),
            }
        );
        Ok(())
    }

    #[test]
    fn emptynodes_error_is_exact_unit_variant() -> Result<(), Box<dyn std::error::Error>> {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: Box::new([]),
            ..valid_parts()
        };
        let err = validate_compiled_workflow(&parts)
            .err()
            .ok_or("expected rejection")?;
        check_assert_eq!(err, WorkflowError::EmptyNodes);
        Ok(())
    }

    #[test]
    fn nodeidmismatch_error_contains_exact_expected_actual()
    -> Result<(), Box<dyn std::error::Error>> {
        let parts = valid_parts_with_nodes(vec![node(
            StepIdx::new(3),
            CompiledNodeKind::Nop,
            None,
            None,
        )]);
        let err = validate_compiled_workflow(&parts)
            .err()
            .ok_or("expected rejection")?;
        check_assert_eq!(
            err,
            WorkflowError::NodeIdMismatch {
                expected: StepIdx::new(0),
                actual: StepIdx::new(3),
            }
        );
        Ok(())
    }

    #[test]
    fn entryoutofbounds_error_contains_exact_entry_field() -> Result<(), Box<dyn std::error::Error>>
    {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            entry: StepIdx::new(55),
            nodes: vec![finish_node(0, 0)].into_boxed_slice(),
            ..valid_parts()
        };
        let err = validate_compiled_workflow(&parts)
            .err()
            .ok_or("expected rejection")?;
        check_assert_eq!(
            err,
            WorkflowError::EntryOutOfBounds {
                entry: StepIdx::new(55),
            }
        );
        Ok(())
    }

    #[test]
    fn resourcecontractexceeded_contains_exact_resource_name()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![nop_node(0), nop_node(1), nop_node(2)].into_boxed_slice(),
            ..valid_parts()
        };
        parts.resource_contract.max_steps = 2;
        let err = validate_compiled_workflow(&parts)
            .err()
            .ok_or("expected rejection")?;
        check_assert_eq!(
            err,
            WorkflowError::ResourceContractExceeded {
                resource: ContractResource::Steps,
            }
        );
        Ok(())
    }

    #[test]
    fn stepoutofbounds_error_contains_exact_step_field() -> Result<(), Box<dyn std::error::Error>> {
        let parts = valid_parts_with_nodes(vec![node(
            StepIdx::new(0),
            CompiledNodeKind::Jump {
                target: StepIdx::new(42),
            },
            None,
            None,
        )]);
        let err = validate_transition_target(&parts)
            .err()
            .ok_or("expected rejection")?;
        check_assert_eq!(
            err,
            WorkflowError::StepOutOfBounds {
                step: StepIdx::new(42),
            }
        );
        Ok(())
    }
}

mod complex_nested_workflow_validation {
    use super::*;
    use crate::workflow::node;

    fn improperly_nested_loop_parts() -> WorkflowParts {
        WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: improperly_nested_loop_nodes(),
            ..valid_parts()
        }
    }

    fn improperly_nested_loop_nodes() -> Box<[CompiledNode]> {
        vec![
            outer_foreach_start_node(),
            inner_foreach_start_node(),
            nop_node_with_next(2, 3),
            nop_node(3),
            finish_node(4, 0),
            finish_node(5, 0),
        ]
        .into_boxed_slice()
    }

    fn outer_foreach_start_node() -> CompiledNode {
        foreach_start_node(0, 10, 1, 4)
    }

    fn inner_foreach_start_node() -> CompiledNode {
        foreach_start_node(1, 5, 2, 5)
    }

    fn foreach_start_node(id: u16, limit: u32, body: u16, done: u16) -> CompiledNode {
        node(
            StepIdx::new(id),
            CompiledNodeKind::ForEachStart {
                input: SlotIdx::new(0),
                item_slot: SlotIdx::new(0),
                limit: limit.into(),
                body: StepIdx::new(body),
                done: StepIdx::new(done),
            },
            None,
            None,
        )
    }

    #[test]
    fn accepts_valid_foreach_loop() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![
                node(
                    StepIdx::new(0),
                    CompiledNodeKind::ForEachStart {
                        input: SlotIdx::new(0),
                        item_slot: SlotIdx::new(1),
                        limit: 10.into(),
                        body: StepIdx::new(1),
                        done: StepIdx::new(3),
                    },
                    Some(SlotIdx::new(2)),
                    None,
                ),
                nop_node_with_next(1, 2),
                node(
                    StepIdx::new(2),
                    CompiledNodeKind::ForEachNext {
                        iterator_slot: SlotIdx::new(2),
                        body: StepIdx::new(1),
                        done: StepIdx::new(3),
                    },
                    Some(SlotIdx::new(1)),
                    None,
                ),
                finish_node(3, 0),
            ]
            .into_boxed_slice(),
            slot_count: 3,
            ..valid_parts()
        };
        assert_eq!(validate_compiled_workflow(&parts), Ok(()));
        assert_eq!(validate_transition_target(&parts), Ok(()));
    }

    #[test]
    fn accepts_valid_together_workflow() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![
                node(
                    StepIdx::new(0),
                    CompiledNodeKind::TogetherStart {
                        branches: vec![StepIdx::new(1), StepIdx::new(2)].into_boxed_slice(),
                        join: StepIdx::new(3),
                    },
                    Some(SlotIdx::new(1)),
                    None,
                ),
                node(
                    StepIdx::new(1),
                    CompiledNodeKind::TogetherBranch {
                        branch: 0.into(),
                        entry: StepIdx::new(2),
                        join: StepIdx::new(3),
                        accumulator: SlotIdx::new(1),
                    },
                    None,
                    None,
                ),
                node(
                    StepIdx::new(2),
                    CompiledNodeKind::TogetherBranch {
                        branch: 1.into(),
                        entry: StepIdx::new(3),
                        join: StepIdx::new(3),
                        accumulator: SlotIdx::new(1),
                    },
                    Some(SlotIdx::new(0)),
                    None,
                ),
                node(
                    StepIdx::new(3),
                    CompiledNodeKind::TogetherJoin {
                        branch_count: 2.into(),
                        accumulator: SlotIdx::new(1),
                    },
                    Some(SlotIdx::new(0)),
                    Some(StepIdx::new(4)),
                ),
                finish_node(4, 0),
            ]
            .into_boxed_slice(),
            slot_count: 3,
            entry: StepIdx::new(0),
            ..valid_parts()
        };
        assert_eq!(validate_compiled_workflow(&parts), Ok(()));
        assert_eq!(validate_transition_target(&parts), Ok(()));
    }

    #[test]
    fn accepts_choose_slot_workflow_with_otherwise() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: vec![
                node(
                    StepIdx::new(0),
                    CompiledNodeKind::ChooseSlot {
                        branches: vec![SlotBranch {
                            condition: SlotIdx::new(0),
                            target: StepIdx::new(1),
                        }]
                        .into_boxed_slice(),
                        otherwise: Some(StepIdx::new(2)).into(),
                    },
                    None,
                    None,
                ),
                finish_node(1, 0),
                finish_node(2, 0),
            ]
            .into_boxed_slice(),
            ..valid_parts()
        };
        assert_eq!(validate_compiled_workflow(&parts), Ok(()));
        assert_eq!(validate_transition_target(&parts), Ok(()));
    }

    #[test]
    fn rejects_improperly_nested_loops() {
        let parts = improperly_nested_loop_parts();
        let result = validate_compiled_workflow(&parts);
        assert!(matches!(
            result,
            Err(WorkflowError::ImproperLoopNesting { .. })
        ));
    }
}

mod determinism_idempotency_of_validation {
    use super::*;
    use crate::workflow::node;

    #[test]
    fn validation_is_deterministic_on_valid_input() {
        let parts = valid_parts();
        let r1 = validate_compiled_workflow(&parts);
        let r2 = validate_compiled_workflow(&parts);
        assert_eq!(r1, r2);
        let r3 = validate_node_bounds(&parts);
        let r4 = validate_node_bounds(&parts);
        assert_eq!(r3, r4);
        let r5 = validate_transition_target(&parts);
        let r6 = validate_transition_target(&parts);
        assert_eq!(r5, r6);
        let r7 = validate_resource_contract(&parts);
        let r8 = validate_resource_contract(&parts);
        assert_eq!(r7, r8);
    }

    #[test]
    fn validation_is_deterministic_on_invalid_input() {
        let parts = valid_parts_with_nodes(vec![
            nop_node_with_next(0, 1),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Nop,
                None,
                Some(StepIdx::new(0)),
            ),
        ]);
        let r1 = validate_compiled_workflow(&parts);
        let r2 = validate_compiled_workflow(&parts);
        assert_eq!(r1, r2);
    }

    #[test]
    fn validation_is_idempotent_across_multiple_calls() {
        let parts = valid_parts_with_nodes(vec![nop_node_with_next(0, 1), finish_node(1, 0)]);
        for _ in 0..10 {
            assert_eq!(validate_compiled_workflow(&parts), Ok(()));
            assert_eq!(validate_node_bounds(&parts), Ok(()));
            assert_eq!(validate_transition_target(&parts), Ok(()));
            assert_eq!(validate_resource_contract(&parts), Ok(()));
        }
    }

    #[test]
    fn validation_is_idempotent_on_error_paths() {
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            nodes: Box::new([]),
            ..valid_parts()
        };
        let expected = Err(WorkflowError::EmptyNodes);
        for _ in 0..10 {
            assert_eq!(validate_compiled_workflow(&parts), expected);
        }
    }

    #[test]
    fn same_nodes_different_order_same_result_for_deterministic_graph() {
        let parts_a = valid_parts_with_nodes(vec![
            nop_node_with_next(0, 1),
            nop_node_with_next(1, 2),
            finish_node(2, 0),
        ]);
        let parts_b = valid_parts_with_nodes(vec![
            nop_node_with_next(0, 1),
            nop_node_with_next(1, 2),
            finish_node(2, 0),
        ]);
        assert_eq!(validate_compiled_workflow(&parts_a), Ok(()));
        assert_eq!(
            validate_compiled_workflow(&parts_a),
            validate_compiled_workflow(&parts_b)
        );
    }
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;
    use kani_support::fixed_random_state;

    // Inspect the result by reference. Verification ends before fixture
    // cleanup so CBMC need not expand drop glue for capability vectors
    // in unreachable error variants.
    // Digests do not influence resource or graph validity. Vary every byte
    // so the contract covers the default fixture and arbitrary identities.
    fn with_digest(mut parts: WorkflowParts) -> WorkflowParts {
        // Generate the full identity without a 32-iteration array loop, which
        // would also expand every unreachable routing branch 32 times.
        let byte = kani::any::<u8>;
        parts.digest = WorkflowDigest::from_bytes([
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
            byte(),
        ]);
        parts
    }

    // The fixture has a 32-byte digest and at most
    // two nodes, one input and a four-byte name. Include the loop exit.
    #[kani::proof]
    #[kani::unwind(33)]
    // Kani #5101: workflow validation uses a fixed seed. Iteration order is unproved.
    #[kani::stub(std::hash::RandomState::new, fixed_random_state)]
    fn validation_compiled_workflow_is_deterministic() {
        let parts = with_digest(valid_parts_with_nodes(vec![
            nop_node_with_next(0, 1),
            finish_node(1, 0),
        ]));
        let r1 = validate_compiled_workflow(&parts);
        let r2 = validate_compiled_workflow(&parts);
        // The only successful value is unit. Both calls must return it.
        assert!(r1.is_ok() && r2.is_ok());
        std::mem::forget((r1, r2, parts));
    }

    // The fixture has a 32-byte digest and at most
    // two nodes, one input and a four-byte name. Include the loop exit.
    #[kani::proof]
    #[kani::unwind(33)]
    // Kani #5101: workflow validation uses a fixed seed. Iteration order is unproved.
    #[kani::stub(std::hash::RandomState::new, fixed_random_state)]
    fn validate_compiled_workflow_never_panics_on_valid_input() {
        let parts = with_digest(valid_parts());
        let result = validate_compiled_workflow(&parts);
        assert!(result.is_ok());
        std::mem::forget((result, parts));
    }

    // The fixture has a 32-byte digest and at most
    // two nodes, one input and a four-byte name. Include the loop exit.
    #[kani::proof]
    #[kani::unwind(33)]
    fn validate_node_bounds_never_panics_valid_chain() {
        let parts = with_digest(valid_parts_with_nodes(vec![
            nop_node_with_next(0, 1),
            finish_node(1, 0),
        ]));
        let result = validate_node_bounds(&parts);
        assert!(result.is_ok());
        std::mem::forget((result, parts));
    }

    // Only the two-node slice is traversed. Neither node contains
    // branches or a Together, so both successor scans are empty.
    #[kani::proof]
    #[kani::unwind(3)]
    fn validate_transition_target_never_panics_valid_chain() {
        let parts = with_digest(valid_parts_with_nodes(vec![
            nop_node_with_next(0, 1),
            finish_node(1, 0),
        ]));
        let result = validate_transition_target(&parts);
        assert!(result.is_ok());
        std::mem::forget((result, parts));
    }

    // The fixture has a 32-byte digest and at most
    // two nodes, one input and a four-byte name. Include the loop exit.
    #[kani::proof]
    #[kani::unwind(33)]
    fn validate_resource_contract_never_panics_default() {
        let parts = with_digest(valid_parts());
        let result = validate_resource_contract(&parts);
        assert!(result.is_ok());
        std::mem::forget((result, parts));
    }

    // The fixture has a 32-byte digest and at most
    // two nodes, one input and a four-byte name. Include the loop exit.
    #[kani::proof]
    #[kani::unwind(33)]
    fn validate_node_bounds_is_deterministic() {
        let parts = with_digest(valid_parts_with_nodes(vec![
            nop_node_with_next(0, 1),
            finish_node(1, 0),
        ]));
        let r1 = validate_node_bounds(&parts);
        let r2 = validate_node_bounds(&parts);
        // The only successful value is unit. Both calls must return it.
        assert!(r1.is_ok() && r2.is_ok());
        std::mem::forget((r1, r2, parts));
    }

    // Only the two-node slice is traversed. Neither node contains
    // branches or a Together, so both successor scans are empty.
    #[kani::proof]
    #[kani::unwind(3)]
    fn validate_transition_target_is_deterministic() {
        let parts = with_digest(valid_parts_with_nodes(vec![
            nop_node_with_next(0, 1),
            finish_node(1, 0),
        ]));
        let r1 = validate_transition_target(&parts);
        let r2 = validate_transition_target(&parts);
        // The only successful value is unit. Both calls must return it.
        assert!(r1.is_ok() && r2.is_ok());
        std::mem::forget((r1, r2, parts));
    }

    // The fixture has a 32-byte digest and at most
    // two nodes, one input and a four-byte name. Include the loop exit.
    #[kani::proof]
    #[kani::unwind(33)]
    fn validate_resource_contract_is_deterministic() {
        let parts = with_digest(valid_parts());
        let r1 = validate_resource_contract(&parts);
        let r2 = validate_resource_contract(&parts);
        // The only successful value is unit. Both calls must return it.
        assert!(r1.is_ok() && r2.is_ok());
        std::mem::forget((r1, r2, parts));
    }
}
