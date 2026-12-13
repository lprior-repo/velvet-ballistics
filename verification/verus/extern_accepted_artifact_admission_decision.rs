#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

#[path = "production_inner/accepted_artifact_admission_decision_production.rs"]
pub mod prod;

verus! {

pub use prod::{
    admission_decision,
    admission_decision_ok,
    SpecAdmissionError,
    SpecAdmissionOutcome,
    SpecArtifactEnvelopeError,
};

}
