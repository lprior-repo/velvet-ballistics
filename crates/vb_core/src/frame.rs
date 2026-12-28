#![forbid(unsafe_code)]

use crate::errors::{CoreError, CoreResult};
use crate::ids::{RunId, SlotIdx, StepIdx};
use crate::value::{SlotCell, SlotValue, Taint};

mod checkpoint;
mod dimensions;
mod handled_failure_rearm;
mod lane_handled_rearm;
pub(crate) mod parallel_capacity;
mod rearm_bounds;
mod transition;
pub use checkpoint::{CheckpointStepState, RunFrameCheckpointV1, RunFrameCheckpointV1Error};
use parallel_capacity::Room;
pub use transition::{StepState, is_valid_step_state_transition};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunFrame {
    run_id: RunId,
    pc: StepIdx,
    executed: u64,
    step_count: u16,
    slot_count: u16,
    max_parallel_in_flight: u16,
    parallel_in_flight: u16,
    states: Box<[StepState]>,
    cells: Box<[SlotCell]>,
}

pub(crate) fn assign_pc(current: &mut StepIdx, count: u16, target: StepIdx) -> Option<()> {
    if target.get() >= count {
        return None;
    }
    *current = target;
    Some(())
}

include!("frame/parts/impl_001_construct.rs");
include!("frame/parts/impl_002_accessors.rs");
include!("frame/parts/impl_003_slots_taints.rs");
include!("frame/parts/impl_004_state_machines.rs");
include!("frame/parts/initialized_slot_entry.rs");

#[cfg(test)]
mod reuse_model;
#[cfg(test)]
mod slot_model;

#[cfg(test)]
#[path = "frame/tests_and_verification.rs"]
mod tests_and_verification;

#[cfg(test)]
#[path = "frame/taint_projection_tests.rs"]
mod taint_projection_tests;

#[cfg(test)]
#[path = "frame/handled_failure_rearm_tests.rs"]
mod handled_failure_rearm_tests;

#[cfg(kani)]
include!("verification/kani/frame_parts_kani_helpers.rs");

#[cfg(kani)]
include!("verification/kani/frame_parts_kani_f1_exhaustive.rs");

#[cfg(kani)]
include!("verification/kani/frame_parts_kani_f2345_transitions.rs");

#[cfg(kani)]
include!("verification/kani/frame_parts_kani_pc_proofs.rs");

#[cfg(kani)]
include!("verification/kani/frame_parts_kani_slot_proofs.rs");

#[cfg(kani)]
include!("verification/kani/frame_parts_kani_parallel.rs");
