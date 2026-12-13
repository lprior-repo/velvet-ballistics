// `emit_single_body_set` `crates/vb_compile/src/mod_compile_lowering/part_04.rs:96-177`.
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/emit_single_body_set_production.rs"]
pub mod prod_src;

pub use prod_src::{
    emit_single_body_set_projection,
    SpecCompileError,
    SlotIdx,
    StepIdx,
    EXPECTED_EXACTLY_ONE_SET_STEP,
    EXPECTED_ONE_SET_STEP,
    FIELD_STEPS,
    PRIMITIVE_AGGREGATE_TAG,
    PRIMITIVE_ASK_TAG,
    PRIMITIVE_CHOOSE_TAG,
    PRIMITIVE_COLLECT_TAG,
    PRIMITIVE_DO_TAG,
    PRIMITIVE_FINISH_TAG,
    PRIMITIVE_FOR_EACH_TAG,
    PRIMITIVE_REPEAT_TAG,
    PRIMITIVE_SAVE_TAG,
    PRIMITIVE_SET_TAG,
    PRIMITIVE_TOGETHER_TAG,
    PRIMITIVE_WAIT_TAG,
};

}
