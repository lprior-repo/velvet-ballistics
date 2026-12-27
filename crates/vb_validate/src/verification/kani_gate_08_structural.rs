#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::{ValidationError, gates::validate_gate_08_accessor_path_segments};
use vb_core::ids::{SlotIdx, StepIdx, SymbolId};
use vb_core::workflow::{AccessorProgram, CompiledNodeKind, PathSegment, WorkflowParts, node};

use super::kani_gate_08_accessor::{valid_paths, workflow_parts_with_accessors};

// The accessor suite covers the full bounded table. For independence
// checks, one symbolic root and segment can exercise each decision and one
// unrelated field can vary independently of all Gate 8 inputs.
fn single_projection() -> WorkflowParts {
    workflow_parts_with_accessors(
        Box::new([AccessorProgram {
            root: kani::any(),
            path: Box::new([kani::any()]),
        }]),
        kani::any(),
        kani::any(),
    )
}

// Gate 8 ignores the rest of the workflow. Empty and singleton witnesses
// exercise both sides of each coverage goal without recursive schema values.
fn structural_parts() -> WorkflowParts {
    let accessors: Box<[AccessorProgram]> = if kani::any() {
        Box::new([])
    } else {
        Box::new([
            AccessorProgram {
                root: SlotIdx::ZERO,
                path: Box::new([]),
            },
            AccessorProgram {
                root: kani::any(),
                path: Box::new([kani::any()]),
            },
        ])
    };
    let mut parts = workflow_parts_with_accessors(accessors, kani::any(), kani::any());
    if kani::any() {
        parts.nodes = Box::new([node(StepIdx::ZERO, CompiledNodeKind::Nop, None, None)]);
    }
    if kani::any() {
        parts.expressions = Box::new([vb_core::workflow::ExprProgram {
            ops: Box::new([]),
            max_stack: 0,
        }]);
    }
    if kani::any() {
        parts.constants = Box::new([vb_core::value::ConstValue::I64(kani::any())]);
    }
    if kani::any() {
        parts.step_names = Box::new([Box::from("x")]);
    }
    parts
}

fn check_projection(parts: WorkflowParts) {
    let result = validate_gate_08_accessor_path_segments(&parts);
    assert_eq!(result.is_ok(), valid_paths(&parts));
    std::mem::forget(parts);
}

#[kani::proof]
fn kani_gate_08_arbitrary_parts_index_sentinel_rejected() {
    // Put the sentinel behind a valid root and prefix. An empty table or
    // earlier root error cannot witness rejection of an invalid index.
    let parts = workflow_parts_with_accessors(
        Box::new([AccessorProgram {
            root: SlotIdx::ZERO,
            path: Box::new([PathSegment::Index(0), PathSegment::Index(u32::MAX)]),
        }]),
        kani::any::<u16>().max(1),
        kani::any(),
    );
    let result = validate_gate_08_accessor_path_segments(&parts);
    kani::assert(
        matches!(
            result,
            Err(ValidationError::AccessorPathInvalid {
                accessor_index: 0,
                segment_index: 1
            })
        ),
        "arbitrary parts with u32::MAX index sentinel is rejected",
    );
    std::mem::forget(parts);
}

#[kani::proof]
// The gate accepts up to 16 segments. The seventeenth triggers the
// length check before iteration, so only 16 segments and the exit are read.
#[kani::unwind(17)]
fn kani_gate_08_full_structure_no_panic() {
    let too_deep: bool = kani::any();
    let path: Box<[PathSegment]> = if too_deep {
        Box::new([PathSegment::Index(0); 17])
    } else {
        Box::new([PathSegment::Index(0); 16])
    };
    let parts = workflow_parts_with_accessors(
        Box::new([AccessorProgram {
            root: SlotIdx::ZERO,
            path,
        }]),
        1,
        kani::any(),
    );
    let result = validate_gate_08_accessor_path_segments(&parts);
    if too_deep {
        assert!(matches!(
            result,
            Err(ValidationError::AccessorPathTooDeep {
                accessor_index: 0,
                depth: 17,
                max: 16
            })
        ));
    } else {
        assert!(result.is_ok());
    }
    std::mem::forget(parts);
}

#[kani::proof]
// Two accessors and a terminating iterator check.
#[kani::unwind(3)]
fn kani_gate_08_structure_coverage() {
    let parts = structural_parts();

    kani::cover(parts.nodes.is_empty(), "empty nodes covered");
    kani::cover(!parts.nodes.is_empty(), "non-empty nodes covered");
    kani::cover(parts.expressions.is_empty(), "empty expressions covered");
    kani::cover(
        !parts.expressions.is_empty(),
        "non-empty expressions covered",
    );
    kani::cover(parts.constants.is_empty(), "empty constants covered");
    kani::cover(!parts.constants.is_empty(), "non-empty constants covered");
    kani::cover(parts.step_names.is_empty(), "empty step_names covered");
    kani::cover(!parts.step_names.is_empty(), "non-empty step_names covered");
    kani::cover(parts.accessors.is_empty(), "zero accessors covered");
    kani::cover(parts.accessors.len() >= 2, "multiple accessors covered");
    kani::cover(
        parts.accessors.iter().any(|a| !a.path.is_empty()),
        "accessors with path covered",
    );

    check_projection(parts);
}

#[kani::proof]
// One accessor/segment plus the iterator exit.
#[kani::unwind(2)]
fn kani_gate_08_arbitrary_resource_contract() {
    // Every field of ResourceContract is symbolic in single_projection.
    check_projection(single_projection());
}

#[kani::proof]
// One accessor/segment plus the iterator exit.
#[kani::unwind(2)]
fn kani_gate_08_step_names_independent_of_slots() {
    let mut parts = single_projection();
    parts.step_names = Box::new([Box::from("a"), Box::from("b")]);
    check_projection(parts);
}

#[kani::proof]
// Two accessors and a terminating iterator check.
#[kani::unwind(3)]
fn kani_gate_08_empty_nodes_valid_accessors_pass() {
    // The first accessor is always valid. A symbolic second entry makes
    // accepting on the strength of the first one alone observable.
    let parts = workflow_parts_with_accessors(
        Box::new([
            AccessorProgram {
                root: SlotIdx::ZERO,
                path: Box::new([]),
            },
            AccessorProgram {
                root: kani::any(),
                path: Box::new([kani::any()]),
            },
        ]),
        kani::any::<u16>().max(1),
        kani::any(),
    );
    let valid = valid_paths(&parts);
    let result = validate_gate_08_accessor_path_segments(&parts);
    kani::assert(
        result.is_ok() == valid,
        "empty nodes with valid accessors pass Gate 8",
    );
    std::mem::forget(parts);
}

#[kani::proof]
// Two accessors plus a terminating iterator check.
#[kani::unwind(3)]
fn kani_gate_08_expressions_with_accessor_refs() {
    let expr_idx = kani::any();
    let acc_idx = vb_core::ids::AccessorIdx::new(kani::any::<u16>().min(1));
    let step0: StepIdx = kani::any();
    let step1: StepIdx = kani::any();
    let slot_count = kani::any::<u16>().max(1);
    let symbols_count = kani::any::<u32>().max(1);
    let slot0 = SlotIdx::new(kani::any::<u16>().min(slot_count - 1));
    let sym0 = SymbolId::new(kani::any::<u32>().min(symbols_count - 1));

    let mut parts = workflow_parts_with_accessors(Box::new([]), slot_count, symbols_count);
    parts.nodes = Box::new([
        node(
            step0,
            CompiledNodeKind::EvalExpr { expr: expr_idx },
            Some(slot0),
            Some(step1),
        ),
        node(
            step1,
            CompiledNodeKind::Finish { result: slot0 },
            None,
            None,
        ),
    ]);
    parts.expressions = Box::new([vb_core::workflow::ExprProgram {
        ops: Box::new([
            vb_core::workflow::ExprOp::LoadAccessor(acc_idx),
            vb_core::workflow::ExprOp::Eq,
        ]),
        max_stack: 1,
    }]);
    parts.accessors = Box::new([
        AccessorProgram {
            root: slot0,
            path: Box::new([PathSegment::Field(sym0)]),
        },
        AccessorProgram {
            root: slot0,
            path: Box::new([PathSegment::Index(0)]),
        },
    ]);
    parts.constants = Box::new([vb_core::value::ConstValue::Null]);
    parts.entry = step0;
    parts.step_names = Box::new([Box::from("eval"), Box::from("finish")]);

    let result = validate_gate_08_accessor_path_segments(&parts);
    kani::assert(result.is_ok(), "expressions with accessor refs pass Gate 8");
    std::mem::forget(parts);
}

#[kani::proof]
// Six accessors, at most five segments and the final iterator check.
#[kani::unwind(7)]
fn kani_gate_08_mixed_accessor_paths() {
    let slot_count = kani::any::<u16>().max(3);
    let symbols_count = kani::any::<u32>().max(1);
    let sym0 = SymbolId::new(kani::any::<u32>().min(symbols_count - 1));
    let sym1 = SymbolId::new(kani::any::<u32>().min(symbols_count - 1));
    let index = || kani::any::<u32>().min(u32::MAX - 1);
    let [idx0, idx1, idx2, idx3, idx4, idx100] =
        [index(), index(), index(), index(), index(), index()];

    let mut parts = workflow_parts_with_accessors(Box::new([]), slot_count, symbols_count);
    parts.nodes = Box::new([node(
        StepIdx::ZERO,
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    )]);
    parts.expressions = Box::new([]);
    parts.accessors = Box::new([
        AccessorProgram {
            root: SlotIdx::ZERO,
            path: Box::new([]),
        },
        AccessorProgram {
            root: SlotIdx::ZERO,
            path: Box::new([PathSegment::Field(sym0)]),
        },
        AccessorProgram {
            root: SlotIdx::ZERO,
            path: Box::new([PathSegment::Index(idx0)]),
        },
        AccessorProgram {
            root: SlotIdx::ZERO,
            path: Box::new([
                PathSegment::Field(sym0),
                PathSegment::Index(idx0),
                PathSegment::Field(sym1),
            ]),
        },
        AccessorProgram {
            root: SlotIdx::new(1),
            path: Box::new([PathSegment::Index(idx100)]),
        },
        AccessorProgram {
            root: SlotIdx::new(2),
            path: Box::new([
                PathSegment::Index(idx0),
                PathSegment::Index(idx1),
                PathSegment::Index(idx2),
                PathSegment::Index(idx3),
                PathSegment::Index(idx4),
            ]),
        },
    ]);
    parts.constants = Box::new([]);
    parts.entry = StepIdx::ZERO;
    parts.step_names = Box::new([Box::from("root")]);

    let result = validate_gate_08_accessor_path_segments(&parts);
    kani::assert(result.is_ok(), "mixed accessor paths pass Gate 8");
    parts.accessors[3].path[1] = PathSegment::Index(u32::MAX);
    parts.accessors[4].root = SlotIdx::new(slot_count);
    assert!(matches!(
        validate_gate_08_accessor_path_segments(&parts),
        Err(ValidationError::AccessorPathInvalid {
            accessor_index: 3,
            segment_index: 1
        })
    ));
    std::mem::forget(parts);
}

#[kani::proof]
// One accessor/segment plus the iterator exit.
#[kani::unwind(2)]
fn kani_gate_08_all_node_kinds_no_panic() {
    let mut parts = single_projection();
    // A single arbitrary kind suffices because Gate 8 never traverses nodes.
    parts.nodes = Box::new([node(StepIdx::ZERO, kani::any(), None, None)]);
    check_projection(parts);
}

#[kani::proof]
// One accessor plus a terminating iterator check.
#[kani::unwind(2)]
fn kani_gate_08_constants_with_symbols() {
    let const_idx = kani::any();
    let step0: StepIdx = kani::any();
    let step1: StepIdx = kani::any();
    let slot_count = kani::any::<u16>().max(1);
    let symbols_count = kani::any::<u32>().max(1);
    let slot0 = SlotIdx::new(kani::any::<u16>().min(slot_count - 1));
    let sym0 = SymbolId::new(kani::any::<u32>().min(symbols_count - 1));

    let mut parts = workflow_parts_with_accessors(Box::new([]), slot_count, symbols_count);
    parts.nodes = Box::new([
        node(
            step0,
            CompiledNodeKind::SetConst { value: const_idx },
            Some(slot0),
            None,
        ),
        node(
            step1,
            CompiledNodeKind::Finish { result: slot0 },
            None,
            None,
        ),
    ]);
    parts.expressions = Box::new([]);
    parts.accessors = Box::new([AccessorProgram {
        root: slot0,
        path: Box::new([]),
    }]);
    parts.constants = Box::new([
        vb_core::value::ConstValue::Null,
        vb_core::value::ConstValue::Bool(true),
        vb_core::value::ConstValue::I64(42),
        vb_core::value::ConstValue::Symbol(sym0),
    ]);
    parts.entry = step0;
    parts.step_names = Box::new([Box::from("set"), Box::from("finish")]);

    let result = validate_gate_08_accessor_path_segments(&parts);
    kani::assert(result.is_ok(), "constants with symbols pass Gate 8");
    std::mem::forget(parts);
}

#[kani::proof]
// Six accessors, at most five segments and the final iterator check.
#[kani::unwind(7)]
fn kani_gate_08_many_accessors_varied_depths() {
    let slot_count = kani::any::<u16>().max(3);
    let symbols_count = kani::any::<u32>().max(1);
    let sym0 = SymbolId::new(kani::any::<u32>().min(symbols_count - 1));
    let sym1 = SymbolId::new(kani::any::<u32>().min(symbols_count - 1));
    let index = || kani::any::<u32>().min(u32::MAX - 1);
    let [idx0, idx1, idx2, idx3, idx4, idx100] =
        [index(), index(), index(), index(), index(), index()];

    let mut parts = workflow_parts_with_accessors(Box::new([]), slot_count, symbols_count);
    parts.nodes = Box::new([node(
        StepIdx::ZERO,
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    )]);
    parts.expressions = Box::new([]);
    parts.accessors = Box::new([
        AccessorProgram {
            root: SlotIdx::ZERO,
            path: Box::new([]),
        },
        AccessorProgram {
            root: SlotIdx::ZERO,
            path: Box::new([PathSegment::Field(sym0)]),
        },
        AccessorProgram {
            root: SlotIdx::ZERO,
            path: Box::new([PathSegment::Index(idx0)]),
        },
        AccessorProgram {
            root: SlotIdx::ZERO,
            path: Box::new([
                PathSegment::Field(sym0),
                PathSegment::Index(idx0),
                PathSegment::Field(sym1),
            ]),
        },
        AccessorProgram {
            root: SlotIdx::new(1),
            path: Box::new([PathSegment::Index(idx100)]),
        },
        AccessorProgram {
            root: SlotIdx::new(2),
            path: Box::new([
                PathSegment::Index(idx0),
                PathSegment::Index(idx1),
                PathSegment::Index(idx2),
                PathSegment::Index(idx3),
                PathSegment::Index(idx4),
            ]),
        },
    ]);
    parts.constants = Box::new([]);
    parts.entry = StepIdx::ZERO;
    parts.step_names = Box::new([Box::from("root")]);

    let result = validate_gate_08_accessor_path_segments(&parts);
    kani::assert(
        result.is_ok(),
        "many accessors with varied depths pass Gate 8",
    );
    std::mem::forget(parts);
}
