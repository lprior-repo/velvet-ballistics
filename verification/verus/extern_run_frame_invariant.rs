//   - `RunFrame`                                <- crates/vb_core/src/frame.rs:58-68
//   - `StepState`                               <- crates/vb_core/src/frame.rs:13-22
//   - `is_valid_step_state_transition`          <- crates/vb_core/src/frame.rs:25-55
//   - `RunFrame::new`                           <- crates/vb_core/src/frame/parts/impl_001_construct.rs:34-54
//   - `RunFrame::reinitialize`                  <- crates/vb_core/src/frame/parts/impl_001_construct.rs:58-92
//   - `RunFrame::pc`                            <- crates/vb_core/src/frame/parts/impl_002_accessors.rs:8-10; returns StepIdx
//   - `RunFrame::step_count`                    <- crates/vb_core/src/frame/parts/impl_002_accessors.rs:18-20
//   - `RunFrame::slot_count`                    <- crates/vb_core/src/frame/parts/impl_002_accessors.rs:23-25
//   - `RunFrame::set_pc`                        <- crates/vb_core/src/frame/parts/impl_002_accessors.rs:65-70
//   - `RunFrame::write_slot_with_taint`         <- crates/vb_core/src/frame/parts/impl_003_slots_taints.rs:18-30
//   - `RunFrame::states_snapshot`               <- crates/vb_core/src/frame/parts/impl_003_slots_taints.rs:64-66
//   - `RunFrame::slots_snapshot`                <- crates/vb_core/src/frame/parts/impl_003_slots_taints.rs:41-46
//   - `RunFrame::taint_snapshot`                <- crates/vb_core/src/frame/parts/impl_003_slots_taints.rs:56-61
//   - `Taint` discriminant set                  <- crates/vb_core/src/value/taint.rs:16-22
//   - `SlotCell` representation                 <- crates/vb_core/src/value/taint.rs:26-29
//   - `SlotValue` discriminant set              <- crates/vb_core/src/value/slot.rs:13-22
//   - `CoreError` relevant variants             <- crates/vb_core/src/errors.rs
//   - `RunId`, `StepIdx`, `SlotIdx`             <- crates/vb_core/src/ids/mod.rs
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/run_frame_invariant_production.rs"]
pub mod run_frame_invariant_production;

pub use run_frame_invariant_production::{
    CoreError,
    CoreResult,
    RunFrame,
    RunId,
    SlotCell,
    SlotIdx,
    SlotValue,
    StepIdx,
    StepState,
    Taint,
    is_valid_step_state_transition,
    run_frame_new,
    run_frame_pc,
    run_frame_reinitialize,
    run_frame_set_pc,
    run_frame_slot_count,
    run_frame_slots_snapshot,
    run_frame_states_snapshot,
    run_frame_step_count,
    run_frame_taint_snapshot,
    run_frame_write_slot_with_taint,
};

}
