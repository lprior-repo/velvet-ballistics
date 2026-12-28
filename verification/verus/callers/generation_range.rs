const CALLS: [&str; 1] = ["generation_range::of_shard"];

#[path = "crates/vb_runtime/src/shard/types/timer_generations.rs"]
mod timer_generations {
impl Shard {
    pub(crate) fn partition_timer_generations(
        &mut self,
        index: usize,
        count: core::num::NonZeroUsize,
    ) -> RuntimeResult<()> {
        let invalid = || crate::RuntimeError::ShardAllocationFailed {
            requested: count.get(),
        };
        let count = u64::try_from(count.get()).map_err(|_| invalid())?;
        let index = u64::try_from(index).map_err(|_| invalid())?;
        let (base, limit) = super::generation_range::of_shard(index, count).ok_or_else(invalid)?;
        self.run_aggregate.retired_generation =
            super::generation_floor::raise(self.run_aggregate.retired_generation, base);
        self.run_aggregate.generation_limit = limit;
        Ok(())
    }

}
}

#[path = "crates/vb_runtime/src/shard/impl_parts/chunk_001/tick_drive.rs"]
mod tick_drive {
impl Shard {
    pub fn next_pending_timer_generation(&self, run: RunId) -> Option<u64> {
        let current = self
            .pending_timer_get(run)
            .map_or(0, |timer| timer.generation);
        crate::shard::timer_authority::next_generation(
            current,
            self.run_aggregate.retired_generation(run),
        )
        .filter(|next| *next <= self.run_aggregate.generation_limit())
    }

}
}
