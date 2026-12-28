#![forbid(unsafe_code)]
use crate::value_store::value_bounds;

use serde::{Deserialize, Serialize};

use crate::ids::{RunId, StepIdx};
use crate::value::{SlotValue, Taint};

use super::{RunFrame, StepState};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunFrameCheckpointV1 {
    pub run_id: RunId,
    pub pc: StepIdx,
    pub executed: u64,
    pub max_parallel_in_flight: u16,
    pub parallel_in_flight: u16,
    pub states: Vec<CheckpointStepState>,
    pub slots: Vec<Option<SlotValue>>,
    pub taint: Vec<Taint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckpointStepState {
    Pending,
    Running,
    Succeeded,
    Failed,
    Skipped,
    Waiting,
    Asking,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunFrameCheckpointV1Error {
    EmptySteps,
    StepCountOverflow,
    SlotCountOverflow,
    SlotTaintLengthMismatch,
    TaintWithoutValue,
    InvalidFrame,
    ParallelCountOutOfBounds,
}

impl RunFrame {
    #[must_use]
    pub fn checkpoint_v1(&self) -> RunFrameCheckpointV1 {
        RunFrameCheckpointV1 {
            run_id: self.run_id,
            pc: self.pc,
            executed: self.executed,
            max_parallel_in_flight: self.max_parallel_in_flight,
            parallel_in_flight: self.parallel_in_flight,
            states: self
                .states
                .iter()
                .copied()
                .map(CheckpointStepState::from)
                .collect(),
            slots: self.slots_snapshot(),
            taint: self.taint_snapshot(),
        }
    }

    pub fn from_checkpoint_v1(
        checkpoint: RunFrameCheckpointV1,
    ) -> Result<Self, RunFrameCheckpointV1Error> {
        let step_count = u16::try_from(checkpoint.states.len())
            .map_err(|_| RunFrameCheckpointV1Error::StepCountOverflow)?;
        let slot_count = u16::try_from(checkpoint.slots.len())
            .map_err(|_| RunFrameCheckpointV1Error::SlotCountOverflow)?;
        if step_count == 0 {
            return Err(RunFrameCheckpointV1Error::EmptySteps);
        }
        if !value_bounds::paired(checkpoint.slots.len(), checkpoint.taint.len()) {
            return Err(RunFrameCheckpointV1Error::SlotTaintLengthMismatch);
        }
        if checkpoint
            .slots
            .iter()
            .zip(&checkpoint.taint)
            .any(|(value, taint)| {
                !value_bounds::valid_cell(value.is_some(), *taint == Taint::Clean)
            })
        {
            return Err(RunFrameCheckpointV1Error::TaintWithoutValue);
        }
        if !value_bounds::within(
            usize::from(checkpoint.parallel_in_flight),
            usize::from(checkpoint.max_parallel_in_flight),
        ) {
            return Err(RunFrameCheckpointV1Error::ParallelCountOutOfBounds);
        }

        if !value_bounds::exists(checkpoint.pc.as_usize(), usize::from(step_count)) {
            return Err(RunFrameCheckpointV1Error::InvalidFrame);
        }
        Ok(Self {
            run_id: checkpoint.run_id,
            pc: checkpoint.pc,
            executed: checkpoint.executed,
            step_count,
            slot_count,
            max_parallel_in_flight: checkpoint.max_parallel_in_flight,
            parallel_in_flight: checkpoint.parallel_in_flight,
            states: checkpoint.states.into_iter().map(StepState::from).collect(),
            cells: checkpoint
                .slots
                .into_iter()
                .zip(checkpoint.taint)
                .map(|(value, taint)| match value {
                    Some(value) => crate::value::SlotCell::value(value, taint),
                    None => crate::value::SlotCell::empty(),
                })
                .collect(),
        })
    }
}

impl From<StepState> for CheckpointStepState {
    fn from(state: StepState) -> Self {
        match state {
            StepState::Pending => Self::Pending,
            StepState::Running => Self::Running,
            StepState::Succeeded => Self::Succeeded,
            StepState::Failed => Self::Failed,
            StepState::Skipped => Self::Skipped,
            StepState::Waiting => Self::Waiting,
            StepState::Asking => Self::Asking,
            StepState::Cancelled => Self::Cancelled,
        }
    }
}

impl From<CheckpointStepState> for StepState {
    fn from(state: CheckpointStepState) -> Self {
        match state {
            CheckpointStepState::Pending => Self::Pending,
            CheckpointStepState::Running => Self::Running,
            CheckpointStepState::Succeeded => Self::Succeeded,
            CheckpointStepState::Failed => Self::Failed,
            CheckpointStepState::Skipped => Self::Skipped,
            CheckpointStepState::Waiting => Self::Waiting,
            CheckpointStepState::Asking => Self::Asking,
            CheckpointStepState::Cancelled => Self::Cancelled,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{RunFrame, RunFrameCheckpointV1, RunFrameCheckpointV1Error};
    use crate::ids::{RunId, SlotIdx, StepIdx};
    use crate::value::{SlotValue, Taint};

    #[test]
    fn frame_checkpoint_roundtrips_all_frame_state() -> Result<(), String> {
        let run = RunId::new(12);
        let mut frame = RunFrame::new(run, StepIdx::new(0), 3, 2)
            .map_err(|error| format!("frame setup failed: {error}"))?;
        frame.set_max_parallel_in_flight(4);
        frame
            .add_parallel_in_flight(1)
            .map_err(|error| format!("parallel setup failed: {error}"))?;
        frame
            .write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(42), Taint::Secret)
            .map_err(|error| format!("slot setup failed: {error}"))?;
        frame
            .mark_running(StepIdx::new(0))
            .map_err(|error| format!("step setup failed: {error}"))?;
        frame
            .mark_succeeded(StepIdx::new(0))
            .map_err(|error| format!("step setup failed: {error}"))?;
        frame
            .set_pc(StepIdx::new(1))
            .map_err(|error| format!("pc setup failed: {error}"))?;
        frame
            .increment_executed()
            .map_err(|error| format!("counter setup failed: {error}"))?;

        let checkpoint = frame.checkpoint_v1();
        let encoded = postcard::to_allocvec(&checkpoint)
            .map_err(|error| format!("checkpoint encode failed: {error}"))?;
        let checkpoint: RunFrameCheckpointV1 = postcard::from_bytes(&encoded)
            .map_err(|error| format!("checkpoint decode failed: {error}"))?;
        let restored = RunFrame::from_checkpoint_v1(checkpoint.clone())
            .map_err(|error| format!("checkpoint restore failed: {error:?}"))?;

        check_assert_eq!(restored.checkpoint_v1(), checkpoint);
        Ok(())
    }

    #[test]
    fn frame_checkpoint_rejects_taint_for_an_uninitialized_slot() {
        let checkpoint = RunFrameCheckpointV1 {
            run_id: RunId::new(3),
            pc: StepIdx::new(0),
            executed: 0,
            max_parallel_in_flight: 0,
            parallel_in_flight: 0,
            states: vec![super::CheckpointStepState::Pending],
            slots: vec![None],
            taint: vec![Taint::Secret],
        };

        assert_eq!(
            RunFrame::from_checkpoint_v1(checkpoint),
            Err(RunFrameCheckpointV1Error::TaintWithoutValue)
        );
    }
}

#[cfg(test)]
#[path = "checkpoint/equivalence_tests.rs"]
mod equivalence_tests;
#[cfg(test)]
#[path = "checkpoint/reference.rs"]
mod reference;
