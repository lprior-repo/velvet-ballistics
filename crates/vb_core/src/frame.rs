#![forbid(unsafe_code)]

use crate::errors::{CoreError, CoreResult};
use crate::ids::{RunId, SlotIdx, StepIdx};
use crate::value::{SlotCell, SlotValue, Taint};

mod checkpoint;
mod handled_failure_rearm;
pub use checkpoint::{CheckpointStepState, RunFrameCheckpointV1, RunFrameCheckpointV1Error};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[non_exhaustive]
pub enum StepState {
    Pending,
    Running,
    Succeeded,
    Failed,
    Skipped,
    Waiting,
    Asking,
    Cancelled,
}

#[must_use]
pub fn is_valid_step_state_transition(current: StepState, new: StepState) -> bool {
    if current == new {
        return true;
    }
    const VALID_TRANSITIONS: &[(StepState, StepState)] = &[
        (StepState::Pending, StepState::Running),
        (StepState::Pending, StepState::Succeeded),
        (StepState::Pending, StepState::Failed),
        (StepState::Pending, StepState::Cancelled),
        (StepState::Pending, StepState::Skipped),
        (StepState::Running, StepState::Succeeded),
        (StepState::Running, StepState::Failed),
        (StepState::Running, StepState::Waiting),
        (StepState::Running, StepState::Asking),
        (StepState::Running, StepState::Cancelled),
        (StepState::Running, StepState::Skipped),
        (StepState::Waiting, StepState::Running),
        (StepState::Asking, StepState::Running),
        (StepState::Succeeded, StepState::Succeeded),
        (StepState::Succeeded, StepState::Pending),
        (StepState::Failed, StepState::Failed),
        (StepState::Cancelled, StepState::Cancelled),
        (StepState::Skipped, StepState::Skipped),
    ];
    for &(f, t) in VALID_TRANSITIONS {
        if f == current && t == new {
            return true;
        }
    }
    false
}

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

include!("frame/parts/impl_001_construct.rs");
include!("frame/parts/impl_002_accessors.rs");
include!("frame/parts/impl_003_slots_taints.rs");
include!("frame/parts/impl_004_state_machines.rs");
include!("frame/parts/initialized_slot_entry.rs");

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
