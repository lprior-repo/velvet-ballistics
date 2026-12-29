#![forbid(unsafe_code)]

use crate::errors::{CoreError, CoreResult};
use crate::ids::{RunId, SlotIdx, StepIdx};
use crate::value::{SlotCell, SlotValue, Taint};

mod checkpoint;
mod dimensions;
mod handled_failure_rearm;
mod lane_handled_rearm;
mod parallel_capacity;
mod rearm_bounds;
mod taint_read;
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

#[cfg(test)]
proptest::proptest! {
    #[test]
    fn frame_dimensions_and_distinct_writes(steps in 1_u16..64, writes in proptest::collection::vec(0_u16..32, 0..96)) {
        let (states, cells) = frame_arrays(usize::from(steps), 32)?;
        proptest::prop_assert_eq!(states.len(), usize::from(steps));
        proptest::prop_assert!(states.iter().all(|s| *s == StepState::Pending));
        proptest::prop_assert_eq!(cells.len(), 32);
        proptest::prop_assert!(cells.iter().all(|cell| !cell.is_initialized()));
        proptest::prop_assert!(try_frame_array(usize::MAX, || 0_u64).is_err());
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, steps, 32)?;
        let mut seen = std::collections::BTreeSet::new();
        for index in writes {
            frame.write_slot(SlotIdx::new(index), SlotValue::Null)?;
            seen.insert(index);
            proptest::prop_assert_eq!(frame.written_slot_count(), u64::try_from(seen.len())?);
        }
    }
}

#[cfg(test)]
#[path = "frame/rearm_write_tests.rs"]
mod rearm_write_tests;
