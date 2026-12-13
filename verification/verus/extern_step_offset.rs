// `StepIdx::checked_add` `crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:159-164` and to the production
// `checked_step_offset` `crates/vb_compile/src/mod_compile_lowering/part_12.rs:199-212`,
// `PrimitiveLoweringLimitExceeded` `crates/vb_compile/src/mod_compile_errors/kind.rs:142` (which is
// `PrimitiveLoweringLimitExceeded` part_12.rs:206-211), and grounds the spec lemmas in the production
// `StepIdx` crates/vb_core/src/ids/mod.rs:49)
// `StepIdx::new` crates/vb_core/src/ids/mod.rs:17-19)
//                                         crates/vb_core/src/ids/mod.rs:49)
//                                         crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:159-164)
//                                         crates/vb_compile/src/mod_compile_errors/kind.rs:142)
//                                         crates/vb_compile/src/mod_compile_lowering/part_12.rs:199-212)
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/step_offset_production.rs"]
pub mod production;

pub use production::{checked_step_offset, SpecCompileError, StepIdx};

//   - StepIdx::checked_add     (production ids/parts/chunk_001_custom_types.rs:159-164)
//   - checked_step_offset      (production mod_compile_lowering/part_12.rs:199-212)
#[verifier::external]
fn prod_methods_drift_check() {
    // `StepIdx::checked_add` Reference every StepIdx method (production ids/mod.rs:17-24 for new/get; ids/parts/chunk_001_custom_types.rs:159-164 for checked_add).
    let id = StepIdx::new(0);
    let _ = StepIdx::get(id);
    let _ = id.checked_add(0u16);

    // payload fields (production mod_compile_errors/kind.rs:142).
    let _err = SpecCompileError::PrimitiveLoweringLimitExceeded {
        primitive: "",
        field: "",
        value: 0,
        limit: 0,
    };

    // (production mod_compile_lowering/part_12.rs:199-212).
    let _ = checked_step_offset(id, 0u16, "", "");
}

}
