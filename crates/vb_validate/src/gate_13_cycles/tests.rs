//! Tests for gate 13: No circular references in slot dependency graph.

use super::*;
use vb_core::ids::{ConstIdx, ExprIdx, StepIdx};

use crate::ValidationError;

use super::super::test_helpers::{copy_node, finish_node, make_parts};

// -- Pass cases --

#[test]
fn accepts_empty_slots() {
    let parts = make_parts(vec![finish_node(0, 0)], 0);
    assert_eq!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Ok(())
    );
}

#[test]
fn accepts_single_slot_no_deps() {
    let node = vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        None,
    );
    let parts = make_parts(vec![node], 1);
    assert_eq!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Ok(())
    );
}

#[test]
fn accepts_linear_chain() {
    let nodes = vec![
        vb_core::workflow::node(
            StepIdx::new(0),
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(0),
            },
            Some(SlotIdx::new(0)),
            Some(StepIdx::new(1)),
        ),
        copy_node(1, 0, 1),
        vb_core::workflow::node(
            StepIdx::new(2),
            CompiledNodeKind::Copy {
                source: SlotIdx::new(1),
            },
            Some(SlotIdx::new(2)),
            None,
        ),
    ];
    let parts = make_parts(nodes, 3);
    assert_eq!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Ok(())
    );
}

#[test]
fn accepts_self_copy_not_cycle() {
    let nodes = vec![vb_core::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Copy {
            source: SlotIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        None,
    )];
    let parts = make_parts(nodes, 1);
    assert_eq!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Ok(())
    );
}

#[test]
fn accepts_diamond_dependency() {
    let nodes = vec![
        vb_core::workflow::node(
            StepIdx::new(0),
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(0),
            },
            Some(SlotIdx::new(0)),
            Some(StepIdx::new(1)),
        ),
        copy_node(1, 0, 1),
        vb_core::workflow::node(
            StepIdx::new(2),
            CompiledNodeKind::Copy {
                source: SlotIdx::new(0),
            },
            Some(SlotIdx::new(2)),
            Some(StepIdx::new(3)),
        ),
        vb_core::workflow::node(
            StepIdx::new(3),
            CompiledNodeKind::BuildList {
                items: Box::new([SlotIdx::new(1), SlotIdx::new(2)]),
            },
            Some(SlotIdx::new(3)),
            None,
        ),
    ];
    let parts = make_parts(nodes, 4);
    assert_eq!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Ok(())
    );
}

#[test]
fn accepts_linear_chain_through_eval_expr() {
    let mut parts = make_parts(
        vec![
            vb_core::workflow::node(
                StepIdx::new(0),
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(1)),
            ),
            vb_core::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::EvalExpr {
                    expr: ExprIdx::new(0),
                },
                Some(SlotIdx::new(1)),
                None,
            ),
        ],
        2,
    );
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([ExprOp::LoadSlot(SlotIdx::new(0))]),
        max_stack: 1,
    }]);
    assert_eq!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Ok(())
    );
}

// -- Fail cases --

#[test]
fn rejects_direct_cycle() {
    let nodes = vec![
        vb_core::workflow::node(
            StepIdx::new(0),
            CompiledNodeKind::Copy {
                source: SlotIdx::new(1),
            },
            Some(SlotIdx::new(0)),
            Some(StepIdx::new(1)),
        ),
        vb_core::workflow::node(
            StepIdx::new(1),
            CompiledNodeKind::Copy {
                source: SlotIdx::new(0),
            },
            Some(SlotIdx::new(1)),
            None,
        ),
    ];
    let parts = make_parts(nodes, 2);
    assert!(matches!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Err(ValidationError::SlotDependencyCycle { .. })
    ));
}

#[test]
fn rejects_three_slot_cycle() {
    let nodes = vec![
        vb_core::workflow::node(
            StepIdx::new(0),
            CompiledNodeKind::Copy {
                source: SlotIdx::new(1),
            },
            Some(SlotIdx::new(0)),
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
                source: SlotIdx::new(0),
            },
            Some(SlotIdx::new(2)),
            None,
        ),
    ];
    let parts = make_parts(nodes, 3);
    assert!(matches!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Err(ValidationError::SlotDependencyCycle { .. })
    ));
}

#[test]
fn rejects_cycle_through_eval_expr() {
    let mut parts = make_parts(
        vec![
            vb_core::workflow::node(
                StepIdx::new(0),
                CompiledNodeKind::EvalExpr {
                    expr: ExprIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(1)),
            ),
            vb_core::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::Copy {
                    source: SlotIdx::new(0),
                },
                Some(SlotIdx::new(1)),
                None,
            ),
        ],
        2,
    );
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([ExprOp::LoadSlot(SlotIdx::new(1))]),
        max_stack: 1,
    }]);
    assert!(matches!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Err(ValidationError::SlotDependencyCycle { .. })
    ));
}

#[test]
fn rejects_three_slot_cycle_through_eval_expr() {
    let mut parts = make_parts(
        vec![
            vb_core::workflow::node(
                StepIdx::new(0),
                CompiledNodeKind::EvalExpr {
                    expr: ExprIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(1)),
            ),
            vb_core::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::Copy {
                    source: SlotIdx::new(0),
                },
                Some(SlotIdx::new(1)),
                Some(StepIdx::new(2)),
            ),
            vb_core::workflow::node(
                StepIdx::new(2),
                CompiledNodeKind::Copy {
                    source: SlotIdx::new(1),
                },
                Some(SlotIdx::new(2)),
                None,
            ),
        ],
        3,
    );
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([ExprOp::LoadSlot(SlotIdx::new(2))]),
        max_stack: 1,
    }]);
    assert!(matches!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Err(ValidationError::SlotDependencyCycle { .. })
    ));
}

#[test]
fn rejects_cycle_through_build_object() {
    let nodes = vec![
        vb_core::workflow::node(
            StepIdx::new(0),
            CompiledNodeKind::BuildObject {
                fields: Box::new([(vb_core::ids::SymbolId::new(1), SlotIdx::new(1))]),
            },
            Some(SlotIdx::new(0)),
            Some(StepIdx::new(1)),
        ),
        vb_core::workflow::node(
            StepIdx::new(1),
            CompiledNodeKind::Copy {
                source: SlotIdx::new(0),
            },
            Some(SlotIdx::new(1)),
            None,
        ),
    ];
    let parts = make_parts(nodes, 2);
    assert!(matches!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Err(ValidationError::SlotDependencyCycle { .. })
    ));
}

// -- LoadAccessor cases --

#[test]
fn accepts_linear_chain_through_load_accessor() {
    let mut parts = make_parts(
        vec![
            vb_core::workflow::node(
                StepIdx::new(0),
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(1)),
            ),
            vb_core::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::EvalExpr {
                    expr: ExprIdx::new(0),
                },
                Some(SlotIdx::new(1)),
                None,
            ),
        ],
        2,
    );
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([ExprOp::LoadAccessor(vb_core::ids::AccessorIdx::new(0))]),
        max_stack: 1,
    }]);
    parts.accessors = Box::new([AccessorProgram {
        root: SlotIdx::new(0),
        path: Box::new([vb_core::workflow::PathSegment::Field(
            vb_core::ids::SymbolId::new(0),
        )]),
    }]);
    assert_eq!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Ok(())
    );
}

#[test]
fn rejects_cycle_through_eval_expr_load_accessor() {
    let mut parts = make_parts(
        vec![
            vb_core::workflow::node(
                StepIdx::new(0),
                CompiledNodeKind::EvalExpr {
                    expr: ExprIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(1)),
            ),
            vb_core::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::Copy {
                    source: SlotIdx::new(0),
                },
                Some(SlotIdx::new(1)),
                None,
            ),
        ],
        2,
    );
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([ExprOp::LoadAccessor(vb_core::ids::AccessorIdx::new(0))]),
        max_stack: 1,
    }]);
    parts.accessors = Box::new([AccessorProgram {
        root: SlotIdx::new(1),
        path: Box::new([vb_core::workflow::PathSegment::Field(
            vb_core::ids::SymbolId::new(0),
        )]),
    }]);
    assert!(matches!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Err(ValidationError::SlotDependencyCycle { .. })
    ));
}

#[test]
fn rejects_three_slot_cycle_through_load_accessor() {
    let mut parts = make_parts(
        vec![
            vb_core::workflow::node(
                StepIdx::new(0),
                CompiledNodeKind::EvalExpr {
                    expr: ExprIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(1)),
            ),
            vb_core::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::Copy {
                    source: SlotIdx::new(0),
                },
                Some(SlotIdx::new(1)),
                Some(StepIdx::new(2)),
            ),
            vb_core::workflow::node(
                StepIdx::new(2),
                CompiledNodeKind::Copy {
                    source: SlotIdx::new(1),
                },
                Some(SlotIdx::new(2)),
                None,
            ),
        ],
        3,
    );
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([ExprOp::LoadAccessor(vb_core::ids::AccessorIdx::new(0))]),
        max_stack: 1,
    }]);
    parts.accessors = Box::new([AccessorProgram {
        root: SlotIdx::new(2),
        path: Box::new([]),
    }]);
    assert!(matches!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Err(ValidationError::SlotDependencyCycle { .. })
    ));
}

#[test]
fn rejects_cycle_through_choose_load_accessor() {
    let mut parts = make_parts(
        vec![
            vb_core::workflow::node(
                StepIdx::new(0),
                CompiledNodeKind::Choose {
                    branches: Box::new([vb_core::workflow::ExprBranch {
                        condition: ExprIdx::new(0),
                        target: StepIdx::new(1),
                    }]),
                    otherwise: vb_core::workflow::BranchContinuation::End,
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(1)),
            ),
            vb_core::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::Copy {
                    source: SlotIdx::new(0),
                },
                Some(SlotIdx::new(1)),
                None,
            ),
        ],
        2,
    );
    parts.expressions = Box::new([ExprProgram {
        ops: Box::new([ExprOp::LoadAccessor(vb_core::ids::AccessorIdx::new(0))]),
        max_stack: 1,
    }]);
    parts.accessors = Box::new([AccessorProgram {
        root: SlotIdx::new(1),
        path: Box::new([]),
    }]);
    assert!(matches!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Err(ValidationError::SlotDependencyCycle { .. })
    ));
}

// -- ConcurrentV3 cycle cases --

#[test]
fn rejects_cycle_through_foreach_concurrent_item_slot_and_join() {
    let nodes = vec![
        vb_core::workflow::node(
            StepIdx::new(0),
            CompiledNodeKind::ForEachConcurrentStart {
                input: SlotIdx::new(0),
                item_slot: SlotIdx::new(1),
                limit: vb_core::ids::FanoutLimit::new(2),
                at_once: vb_core::ids::BranchCount::new(1),
                body: StepIdx::new(1),
                join: StepIdx::new(3),
            },
            None,
            None,
        ),
        copy_node(1, 1, 2),
        vb_core::workflow::node(
            StepIdx::new(2),
            CompiledNodeKind::ConcurrentLaneEnd {
                owner: StepIdx::new(0),
                result: Some(SlotIdx::new(2)),
            },
            None,
            Some(StepIdx::new(3)),
        ),
        vb_core::workflow::node(
            StepIdx::new(3),
            CompiledNodeKind::ConcurrentGroupJoin {
                owner: StepIdx::new(0),
            },
            Some(SlotIdx::new(0)),
            Some(StepIdx::new(4)),
        ),
        finish_node(4, 0),
    ];
    let parts = make_parts(nodes, 3);
    assert!(matches!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Err(ValidationError::SlotDependencyCycle { .. })
    ));
}

#[test]
fn rejects_cycle_through_together_concurrent_lane_end_and_join() {
    let nodes = vec![
        vb_core::workflow::node(
            StepIdx::new(0),
            CompiledNodeKind::TogetherConcurrentStart {
                branches: Box::new([StepIdx::new(1)]),
                join: StepIdx::new(3),
            },
            None,
            None,
        ),
        copy_node(1, 0, 1),
        vb_core::workflow::node(
            StepIdx::new(2),
            CompiledNodeKind::ConcurrentLaneEnd {
                owner: StepIdx::new(0),
                result: Some(SlotIdx::new(1)),
            },
            None,
            Some(StepIdx::new(3)),
        ),
        vb_core::workflow::node(
            StepIdx::new(3),
            CompiledNodeKind::ConcurrentGroupJoin {
                owner: StepIdx::new(0),
            },
            Some(SlotIdx::new(0)),
            Some(StepIdx::new(4)),
        ),
        finish_node(4, 0),
    ];
    let parts = make_parts(nodes, 2);
    assert!(matches!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Err(ValidationError::SlotDependencyCycle { .. })
    ));
}

#[test]
fn rejects_cycle_through_first_success_lane_end_and_join() {
    let nodes = vec![
        vb_core::workflow::node(
            StepIdx::new(0),
            CompiledNodeKind::FirstSuccessStart {
                branches: Box::new([StepIdx::new(1)]),
                join: StepIdx::new(3),
            },
            None,
            None,
        ),
        copy_node(1, 0, 1),
        vb_core::workflow::node(
            StepIdx::new(2),
            CompiledNodeKind::ConcurrentLaneEnd {
                owner: StepIdx::new(0),
                result: Some(SlotIdx::new(1)),
            },
            None,
            Some(StepIdx::new(3)),
        ),
        vb_core::workflow::node(
            StepIdx::new(3),
            CompiledNodeKind::ConcurrentGroupJoin {
                owner: StepIdx::new(0),
            },
            Some(SlotIdx::new(0)),
            Some(StepIdx::new(4)),
        ),
        finish_node(4, 0),
    ];
    let parts = make_parts(nodes, 2);
    assert!(matches!(
        crate::gate_13_cycles::validate_gate_13_no_slot_cycles(&parts),
        Err(ValidationError::SlotDependencyCycle { .. })
    ));
}
