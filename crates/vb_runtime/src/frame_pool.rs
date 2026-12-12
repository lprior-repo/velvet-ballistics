#![forbid(unsafe_code)]

use vb_core::errors::CoreResult;
use vb_core::frame::RunFrame;
use vb_core::ids::{RunId, StepIdx};

const MAX_POOL_CAPACITY: usize = 4_096;

#[derive(Debug)]
pub struct FramePool {
    frames: Vec<RunFrame>,
    step_count: u16,
    slot_count: u16,
    capacity: usize,
}

impl FramePool {
    pub fn new(step_count: u16, slot_count: u16, capacity: usize) -> CoreResult<Self> {
        if capacity == 0 || capacity > MAX_POOL_CAPACITY {
            return Err(vb_core::errors::CoreError::ResourceLimitExceeded {
                resource: "frame_pool_capacity",
            });
        }
        let mut frames = Vec::with_capacity(capacity);
        for _ in 0..capacity {
            match RunFrame::new(RunId::ZERO, StepIdx::ZERO, step_count, slot_count) {
                Ok(frame) => frames.push(frame),
                Err(_) => {
                    return Err(vb_core::errors::CoreError::InvalidCompiledWorkflow {
                        reason: "step_count_zero",
                    });
                }
            }
        }
        Ok(Self {
            frames,
            step_count,
            slot_count,
            capacity,
        })
    }

    pub fn take(&mut self, run_id: RunId, first_step: StepIdx) -> CoreResult<RunFrame> {
        let mut frame = self
            .frames
            .pop()
            .ok_or(vb_core::errors::CoreError::AllocationFailed)?;
        if let Err(error) = frame.reinitialize(run_id, first_step, self.step_count, self.slot_count)
        {
            self.frames.push(frame);
            return Err(error);
        }
        Ok(frame)
    }

    pub fn release(&mut self, frame: RunFrame) {
        if frame.step_count() != self.step_count || frame.slot_count() != self.slot_count {
            return;
        }
        if self.frames.len() >= self.capacity {
            return;
        }
        self.frames.push(frame);
    }

    #[must_use]
    pub fn available(&self) -> usize {
        self.frames.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }
}

#[cfg(test)]
#[path = "frame_pool/tests.rs"]
mod tests;
