#![forbid(unsafe_code)]
#![allow(dead_code)]

use vstd::prelude::*;

#[path = "production_inner/capability_artifact_production.rs"]
pub mod prod;

verus! {

pub use prod::{
    admit_artifact_run_with_certificate_floor,
    SpecAdmitError,
    SpecCapability,
    SpecRuntimePolicy,
};

}
