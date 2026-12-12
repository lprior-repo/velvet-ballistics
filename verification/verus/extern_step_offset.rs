#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/step_offset_production.rs"]
pub mod production;

pub use production::{checked_step_offset, SpecCompileError, StepIdx};

#[verifier::external]
fn prod_methods_drift_check() {
    let id = StepIdx::new(0);
    let _ = StepIdx::get(id);
    let _ = id.checked_add(0u16);

    let _err = SpecCompileError::PrimitiveLoweringLimitExceeded {
        primitive: "",
        field: "",
        value: 0,
        limit: 0,
    };

    let _ = checked_step_offset(id, 0u16, "", "");
}

}
