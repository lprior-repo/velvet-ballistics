// `emit_single_body_set` `crates/vb_compile/src/mod_compile_lowering/part_04.rs:96-177` and
// `crates/vb_compile/src/mod_compile_lowering/part_05_digest.rs:96-108`.
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]
#![allow(unused_imports)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/error_parity_production.rs"]
pub mod prod_src;

// (`crates/vb_core/src/workflow/node_kind.rs:12-153`) so a field drift
#[verifier::external]
fn compiled_node_kind_drift_check() {
    let _kind = prod_src::CompiledNodeKind::SetConst { value: prod_src::ConstIdx::new(0) };
    let _kind = prod_src::CompiledNodeKind::Do {
        action: prod_src::ActionId::new(0),
        input: prod_src::SlotIdx::new(0),
    };
}

pub use prod_src::{
    ActionId,
    body_constant_index,
    canonical_primitive_name,
    ChooseBranch,
    CompileError,
    CompileErrors,
    CompiledNode,
    CompiledNodeKind,
    emit_single_body_set,
    ErrorHandlerAst,
    integer_error_value,
    is_do_primitive,
    is_set_primitive,
    lower_set,
    make_do_primitive,
    make_primitive_by_name,
    make_set_primitive,
    make_step_ast,
    RetryPolicy,
    ScalarValue,
    SlotCompiler,
    SlotIdx,
    StepAst,
    StepIdx,
    StepPrimitive,
    TogetherBranch,
};

// (`crates/vb_core/src/workflow/node.rs:8-12`) so a field drift
#[verifier::external]
fn compiled_node_shape_drift_check() {
    let node_step = prod_src::StepIdx::new(0);
    let node_slot = prod_src::SlotIdx::new(0);
    let _node = prod_src::CompiledNode {
        retry: None,
        id: node_step,
        output: prod_src::NodeOutput::Slot(node_slot),
        routing: prod_src::NodeRouting {
            next: prod_src::NodeContinuation::Step(node_step),
            error: prod_src::ErrorRouting::Handler {
                handler: node_step,
                error_slot: Some(node_slot),
            },
        },
        kind: prod_src::CompiledNodeKind::SetConst { value: prod_src::ConstIdx::new(0) },
    };
    let _node = prod_src::CompiledNode {
        retry: None,
        id: node_step,
        output: prod_src::NodeOutput::Discard,
        routing: prod_src::NodeRouting {
            next: prod_src::NodeContinuation::End,
            error: prod_src::ErrorRouting::None,
        },
        kind: prod_src::CompiledNodeKind::SetConst { value: prod_src::ConstIdx::new(0) },
    };
}

}
