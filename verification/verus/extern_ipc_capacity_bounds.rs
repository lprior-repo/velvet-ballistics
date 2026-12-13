//   - `MirrorIpcError` (3-variant subset enum)        <- crates/vb_ipc/src/error.rs:10-49
//   - `MirrorQueueCapacity` (struct)                 <- crates/vb_ipc/src/bounded.rs:10
//   - `MirrorQueueCapacity::new`                     <- crates/vb_ipc/src/bounded.rs:13-15
//   - `MirrorMaxPayloadBytes` (struct)               <- crates/vb_ipc/src/bounded.rs:24
//   - `MirrorMaxPayloadBytes::new`                   <- crates/vb_ipc/src/bounded.rs:32-34
//   - `MirrorMaxPayloadBytes::DEFAULT` (=1_048_576)  <- crates/vb_ipc/src/bounded.rs:27-30
//   - `MirrorBoundedPayload` (struct)                <- crates/vb_ipc/src/bounded.rs:42
//   - `MirrorBoundedPayload::new`                    <- crates/vb_ipc/src/bounded.rs:45-54
//   - `MirrorMemoryIngress` (struct)                 <- crates/vb_ipc/src/ingress.rs:59-62
//   - `MirrorMemoryIngress::bounded`                 <- crates/vb_ipc/src/ingress.rs:66-69
//   - `MirrorMemoryIngress::try_submit`              <- crates/vb_ipc/src/ingress.rs:79-81, 108-113
//   - `MirrorMemoryIngress::len`                     <- crates/vb_ipc/src/ingress.rs:92-94
//   - `MirrorMemoryIngress::is_empty`                <- crates/vb_ipc/src/ingress.rs:97-99
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/ipc_capacity_bounds_production.rs"]
pub mod production_inner;

}
pub use production_inner::*;
