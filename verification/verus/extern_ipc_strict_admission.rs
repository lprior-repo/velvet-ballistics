//   - `StrictAdmissionRefinement` (struct)             <- crates/vb_runtime/src/ipc_refinement.rs:17-21
//   - `is_refined`                                     <- crates/vb_runtime/src/ipc_refinement.rs:25-27
//   - `evidence_complete_projection`                  <- derived projection
//   - `strict_admission_refinement`                   <- crates/vb_runtime/src/ipc_refinement.rs:91-102
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/ipc_strict_admission_production.rs"]
pub mod production_inner;

}
pub use production_inner::*;
