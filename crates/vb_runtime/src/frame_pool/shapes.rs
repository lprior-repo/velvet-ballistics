#![forbid(unsafe_code)]

use indexmap::IndexMap;
use vb_core::errors::CoreResult;
use vb_core::frame::RunFrame;
use vb_core::ids::{RunId, StepIdx};

use super::admission::shard_capacity;
use super::{FramePool, Keep, MAX_IDLE_FRAMES, frame_bytes, on_release};

type Shape = (u16, u16);

/// Memory that a shard keeps in frames that no run holds.
const MAX_IDLE_BYTES: u64 = 8_388_608;
const MAX_SHAPES: usize = 64;

/// The frame pools of a shard, least recently used shape first.
#[derive(Debug, Default)]
pub(crate) struct FramePools {
    pools: IndexMap<Shape, FramePool>,
}

impl FramePools {
    /// A frame for a run. The shard bounds its active runs, so a shape that
    /// has handed out its whole capacity still gives a frame it will not keep.
    pub(crate) fn take(
        &mut self,
        run: RunId,
        entry: StepIdx,
        shape: Shape,
        max_active_runs: usize,
    ) -> CoreResult<RunFrame> {
        let pool = self.pool(shape, max_active_runs)?;
        if pool.is_empty() {
            return RunFrame::new(run, entry, shape.0, shape.1);
        }
        pool.take(run, entry)
    }

    fn pool(&mut self, shape: Shape, max_active_runs: usize) -> CoreResult<&mut FramePool> {
        let pool = match self.pools.shift_remove(&shape) {
            Some(pool) => pool,
            None => FramePool::new(shape.0, shape.1, shard_capacity(max_active_runs))?,
        };
        if self.pools.len() >= MAX_SHAPES {
            self.pools.shift_remove_index(0);
        }
        Ok(self.pools.entry(shape).or_insert(pool))
    }

    pub(crate) fn release(&mut self, frame: RunFrame) {
        let shape = (frame.step_count(), frame.slot_count());
        for _ in 0..=self.pools.len() {
            match self.decide(shape) {
                Some(Keep::Store) => {
                    if let Some(pool) = self.pools.get_mut(&shape) {
                        pool.release(frame);
                    }
                    return;
                }
                Some(Keep::MakeRoom) if self.drop_oldest_other(shape) => {}
                Some(Keep::MakeRoom | Keep::Drop) => {
                    if let Some(pool) = self.pools.get_mut(&shape) {
                        pool.give_back();
                    }
                    return;
                }
                None => return,
            }
        }
    }

    fn decide(&self, shape: Shape) -> Option<Keep> {
        let idle = self.pools.get(&shape)?.idle();
        let frame = frame_bytes(shape.0, shape.1);
        Some(on_release(
            idle,
            MAX_IDLE_FRAMES,
            self.idle_bytes(),
            frame,
            MAX_IDLE_BYTES,
        ))
    }

    fn drop_oldest_other(&mut self, shape: Shape) -> bool {
        let oldest = self.pools.keys().position(|other| *other != shape);
        oldest
            .and_then(|index| self.pools.shift_remove_index(index))
            .is_some()
    }

    /// Memory of the frames that no run holds.
    pub(crate) fn idle_bytes(&self) -> u64 {
        self.pools
            .values()
            .map(FramePool::idle_bytes)
            .fold(0, u64::saturating_add)
    }

    pub(crate) fn values(&self) -> impl Iterator<Item = &FramePool> {
        self.pools.values()
    }

    #[cfg(test)]
    pub(crate) fn get(&self, shape: &Shape) -> Option<&FramePool> {
        self.pools.get(shape)
    }
}

#[cfg(test)]
mod tests;
