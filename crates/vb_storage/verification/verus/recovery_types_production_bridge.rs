// against `crates/vb_storage/src/recovery/types/runtime.rs:8-28, crates/vb_storage/src/recovery/types/hydration.rs:5-8,
// crates/vb_storage/src/recovery/types/recovered.rs:5-11, crates/vb_storage/src/recovery/types/unsupported.rs:3-9`.
#![allow(dead_code)]
#![allow(non_snake_case)]

#[path = "../../../../verification/verus/recovery_types_production_bridge.rs"]
mod canonical_bridge;

pub use canonical_bridge::*;
