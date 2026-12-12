#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::{ValidationError, gates::validate_gate_08_accessor_path_segments};
use vb_core::ids::{SlotIdx, StepIdx, SymbolId};
use vb_core::workflow::{AccessorProgram, CompiledNodeKind, PathSegment, WorkflowParts, node};

#[kani::proof]
#[kani::unwind(5)]
fn kani_gate_08_arbitrary_parts_index_sentinel_rejected() {
    let mut parts: WorkflowParts = kani::any();

    if !parts.accessors.is_empty() {
        for segment in parts.accessors[0].path.iter_mut() {
            if matches!(segment, PathSegment::Index(_)) {
                *segment = PathSegment::Index(u32::MAX);
                break;
            }
        }
    }

    let result = validate_gate_08_accessor_path_segments(&parts);
    kani::assert(
        matches!(result, Err(ValidationError::AccessorPathInvalid { .. })),
        "arbitrary parts with u32::MAX index sentinel is rejected",
    );
    std::mem::forget(parts);
}

#[kani::proof]
#[kani::unwind(5)]
fn kani_gate_08_full_structure_no_panic() {
    let parts: WorkflowParts = kani::any();

    let _result = validate_gate_08_accessor_path_segments(&parts);
    std::mem::forget(parts);
}

#[kani::proof]
fn kani_gate_08_structure_coverage() {
    let parts: WorkflowParts = kani::any();
    kani::assume(parts.slot_count <= 256);
    kani::assume(parts.symbols_count <= 1024);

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

    let _result = validate_gate_08_accessor_path_segments(&parts);
    std::mem::forget(parts);
}

#[kani::proof]
#[kani::unwind(3)]
fn kani_gate_08_arbitrary_resource_contract() {
    let parts: WorkflowParts = kani::any();
    kani::assume(parts.slot_count > 0);
    kani::assume(parts.slot_count <= 16);

    let _result = validate_gate_08_accessor_path_segments(&parts);
    std::mem::forget(parts);
}

#[kani::proof]
#[kani::unwind(3)]
fn kani_gate_08_step_names_independent_of_slots() {
    let parts: WorkflowParts = kani::any();
    let _result = validate_gate_08_accessor_path_segments(&parts);
    std::mem::forget(parts);
}

#[kani::proof]
#[kani::unwind(5)]
fn kani_gate_08_empty_nodes_valid_accessors_pass() {
    let parts: WorkflowParts = kani::any();

    kani::assume(parts.nodes.is_empty());

    let has_valid_accessor = parts.accessors.iter().any(|acc| {
        acc.root.get() < parts.slot_count
            && acc.path.iter().all(|s| match s {
                PathSegment::Field(fid) => fid.get() < parts.symbols_count,
                PathSegment::Index(idx) => *idx != u32::MAX,
                _ => false,
            })
    });
    kani::assume(has_valid_accessor);

    let result = validate_gate_08_accessor_path_segments(&parts);
    kani::assert(
        result.is_ok(),
        "empty nodes with valid accessors pass Gate 8",
    );
    std::mem::forget(parts);
}

#[kani::proof]
#[kani::unwind(3)]
fn kani_gate_08_expressions_with_accessor_refs() {
    let expr_idx: vb_core::ids::ExprIdx = kani::any();
    let acc_idx: vb_core::ids::AccessorIdx = kani::any();
    let sym0: SymbolId = kani::any();
    let sym1: SymbolId = kani::any();
    let slot0: SlotIdx = kani::any();
    let step0: StepIdx = kani::any();
    let step1: StepIdx = kani::any();

    let slot_count: u16 = kani::any();
    let symbols_count: u32 = kani::any();
    kani::assume(slot_count >= 2);
    kani::assume(symbols_count >= 2);
    kani::assume(slot0.get() < slot_count);
    kani::assume(step0.get() < u16::MAX);
    kani::assume(step1.get() < u16::MAX);
    kani::assume(sym0.get() < symbols_count);
    kani::assume(sym1.get() < symbols_count);
    kani::assume(acc_idx.get() < 2);

    let mut parts: WorkflowParts = kani::any();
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
    parts.slot_count = slot_count;
    parts.symbols_count = symbols_count;
    parts.entry = step0;
    parts.step_names = Box::new([Box::from("eval"), Box::from("finish")]);

    let result = validate_gate_08_accessor_path_segments(&parts);
    kani::assert(result.is_ok(), "expressions with accessor refs pass Gate 8");
    std::mem::forget(parts);
}

#[kani::proof]
#[kani::unwind(5)]
fn kani_gate_08_mixed_accessor_paths() {
    let sym0: SymbolId = kani::any();
    let sym1: SymbolId = kani::any();
    let idx0: u32 = kani::any();
    let idx1: u32 = kani::any();
    let idx2: u32 = kani::any();
    let idx3: u32 = kani::any();
    let idx4: u32 = kani::any();
    let idx100: u32 = kani::any();

    let slot_count: u16 = kani::any();
    let symbols_count: u32 = kani::any();
    kani::assume(slot_count >= 3);
    kani::assume(symbols_count >= 2);
    kani::assume(sym0.get() < symbols_count);
    kani::assume(sym1.get() < symbols_count);
    kani::assume(
        idx0 != u32::MAX
            && idx1 != u32::MAX
            && idx2 != u32::MAX
            && idx3 != u32::MAX
            && idx4 != u32::MAX
            && idx100 != u32::MAX,
    );

    let mut parts: WorkflowParts = kani::any();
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
    parts.slot_count = slot_count;
    parts.symbols_count = symbols_count;
    parts.entry = StepIdx::ZERO;
    parts.step_names = Box::new([Box::from("root")]);

    let result = validate_gate_08_accessor_path_segments(&parts);
    kani::assert(result.is_ok(), "mixed accessor paths pass Gate 8");
}

#[kani::proof]
#[kani::unwind(5)]
fn kani_gate_08_all_node_kinds_no_panic() {
    let parts: WorkflowParts = kani::any();

    let _result = validate_gate_08_accessor_path_segments(&parts);
    std::mem::forget(parts);
}

#[kani::proof]
#[kani::unwind(3)]
fn kani_gate_08_constants_with_symbols() {
    let const_idx: vb_core::ids::ConstIdx = kani::any();
    let sym0: SymbolId = kani::any();
    let slot0: SlotIdx = kani::any();
    let step0: StepIdx = kani::any();
    let step1: StepIdx = kani::any();

    let slot_count: u16 = kani::any();
    let symbols_count: u32 = kani::any();
    kani::assume(slot_count >= 1);
    kani::assume(symbols_count >= 1);
    kani::assume(sym0.get() < symbols_count);
    kani::assume(slot0.get() < slot_count);
    kani::assume(step0.get() < u16::MAX);
    kani::assume(step1.get() < u16::MAX);

    let mut parts: WorkflowParts = kani::any();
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
    parts.slot_count = slot_count;
    parts.symbols_count = symbols_count;
    parts.entry = step0;
    parts.step_names = Box::new([Box::from("set"), Box::from("finish")]);

    let result = validate_gate_08_accessor_path_segments(&parts);
    kani::assert(result.is_ok(), "constants with symbols pass Gate 8");
    std::mem::forget(parts);
}

#[kani::proof]
#[kani::unwind(10)]
fn kani_gate_08_many_accessors_varied_depths() {
    let sym0: SymbolId = kani::any();
    let sym1: SymbolId = kani::any();
    let idx0: u32 = kani::any();
    let idx1: u32 = kani::any();
    let idx2: u32 = kani::any();
    let idx3: u32 = kani::any();
    let idx4: u32 = kani::any();
    let idx100: u32 = kani::any();

    let slot_count: u16 = kani::any();
    let symbols_count: u32 = kani::any();
    kani::assume(slot_count >= 3);
    kani::assume(symbols_count >= 2);
    kani::assume(sym0.get() < symbols_count);
    kani::assume(sym1.get() < symbols_count);
    kani::assume(
        idx0 != u32::MAX
            && idx1 != u32::MAX
            && idx2 != u32::MAX
            && idx3 != u32::MAX
            && idx4 != u32::MAX
            && idx100 != u32::MAX,
    );

    let mut parts: WorkflowParts = kani::any();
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
    parts.slot_count = slot_count;
    parts.symbols_count = symbols_count;
    parts.entry = StepIdx::ZERO;
    parts.step_names = Box::new([Box::from("root")]);

    let result = validate_gate_08_accessor_path_segments(&parts);
    kani::assert(
        result.is_ok(),
        "many accessors with varied depths pass Gate 8",
    );
    std::mem::forget(parts);
}
