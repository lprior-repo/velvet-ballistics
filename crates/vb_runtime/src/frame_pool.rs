#![forbid(unsafe_code)]

use vb_core::errors::{CoreError, CoreResult};
use vb_core::frame::RunFrame;
use vb_core::ids::{RunId, StepIdx};
use vb_core::value::SlotCell;

mod keep;
pub(crate) use keep::{Keep, on_release};
mod shapes;
pub(crate) use shapes::FramePools;

mod admission;
#[cfg(test)]
use admission::MAX_POOL_CAPACITY;
use admission::{Admission, admit};
const MAX_IDLE_FRAMES: usize = 16;

/// Frames of one shape. `capacity` runs may hold a frame at the same time.
/// A frame is allocated when a run takes it, and few are kept when runs end.
#[derive(Debug)]
pub struct FramePool {
    frames: Vec<RunFrame>,
    step_count: u16,
    slot_count: u16,
    capacity: usize,
    available: usize,
}

fn idle_storage(count: usize) -> CoreResult<Vec<RunFrame>> {
    let mut frames = Vec::new();
    frames
        .try_reserve_exact(count)
        .map_err(|_| CoreError::AllocationFailed)?;
    Ok(frames)
}

impl FramePool {
    pub fn new(step_count: u16, slot_count: u16, capacity: usize) -> CoreResult<Self> {
        match admit(step_count, capacity) {
            Admission::BadCapacity => {
                return Err(CoreError::ResourceLimitExceeded {
                    resource: "frame_pool_capacity",
                });
            }
            Admission::NoSteps => {
                return Err(CoreError::InvalidCompiledWorkflow {
                    reason: "step_count_zero",
                });
            }
            Admission::Ready => {}
        }
        Ok(Self {
            frames: idle_storage(capacity.min(MAX_IDLE_FRAMES))?,
            step_count,
            slot_count,
            capacity,
            available: capacity,
        })
    }

    pub fn take(&mut self, run_id: RunId, first_step: StepIdx) -> CoreResult<RunFrame> {
        let available = self
            .available
            .checked_sub(1)
            .ok_or(CoreError::AllocationFailed)?;
        let frame = self.fresh_or_idle(run_id, first_step)?;
        self.available = available;
        Ok(frame)
    }

    fn fresh_or_idle(&mut self, run_id: RunId, first_step: StepIdx) -> CoreResult<RunFrame> {
        let (steps, slots) = (self.step_count, self.slot_count);
        let Some(mut frame) = self.frames.pop() else {
            return RunFrame::new(run_id, first_step, steps, slots);
        };
        if let Err(error) = frame.reinitialize(run_id, first_step, steps, slots) {
            self.frames.push(frame);
            return Err(error);
        }
        Ok(frame)
    }

    pub fn release(&mut self, frame: RunFrame) {
        let same_shape =
            frame.step_count() == self.step_count && frame.slot_count() == self.slot_count;
        if !same_shape || self.available >= self.capacity {
            return;
        }
        self.give_back();
        if self.frames.len() < MAX_IDLE_FRAMES {
            self.frames.push(frame);
        }
    }

    /// A run ended and its frame is not kept.
    fn give_back(&mut self) {
        self.available = self.available.saturating_add(1).min(self.capacity);
    }

    /// Frames that runs may still take, whether allocated already or not.
    #[must_use]
    pub fn available(&self) -> usize {
        self.available
    }

    /// Allocated frames that no run holds.
    #[must_use]
    pub fn idle(&self) -> usize {
        self.frames.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.available == 0
    }

    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    fn idle_bytes(&self) -> u64 {
        let idle = u64::try_from(self.frames.len()).unwrap_or(u64::MAX);
        idle.saturating_mul(frame_bytes(self.step_count, self.slot_count))
    }
}

/// Memory of one frame of this shape.
fn frame_bytes(step_count: u16, slot_count: u16) -> u64 {
    let array = |count: u16, size: usize| {
        u64::try_from(size)
            .unwrap_or(u64::MAX)
            .saturating_mul(u64::from(count))
    };
    array(1, size_of::<RunFrame>())
        .saturating_add(array(step_count, size_of::<vb_core::StepState>()))
        .saturating_add(array(slot_count, size_of::<SlotCell>()))
}

#[cfg(test)]
#[path = "frame_pool/tests.rs"]
mod tests;
