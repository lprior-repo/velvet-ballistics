// A queued submission can move to a different shard before admission. Disjoint
// ranges keep the old shard's volatile tokens invalid if the same ID is reused.
// Storage-backed generations continue to use the persisted event sequence.
impl Shard {
    pub(crate) fn partition_timer_generations(
        &mut self,
        index: usize,
        count: core::num::NonZeroUsize,
    ) -> RuntimeResult<()> {
        let invalid = || crate::RuntimeError::ShardAllocationFailed {
            requested: count.get(),
        };
        let width = u64::MAX
            .checked_div(u64::try_from(count.get()).map_err(|_| invalid())?)
            .ok_or_else(invalid)?;
        let base = width
            .checked_mul(u64::try_from(index).map_err(|_| invalid())?)
            .ok_or_else(invalid)?;
        let limit = base.checked_add(width).ok_or_else(invalid)?;
        self.run_aggregate.retired_generation = base;
        self.run_aggregate.generation_limit = limit;
        Ok(())
    }
}

impl RunAggregate {
    pub(crate) fn generation_limit(&self) -> u64 {
        self.generation_limit
    }

    pub(crate) fn retired_generation(&self, run: RunId) -> u64 {
        self.manual_generations
            .get(&run)
            .copied()
            .unwrap_or(0)
            .max(self.retired_generation)
    }

    fn retire_generation(&mut self, run: RunId, generation: u64) {
        if let Some(manual) = self.manual_generations.get_mut(&run) {
            *manual = (*manual).max(generation);
        } else {
            self.retired_generation = self.retired_generation.max(generation);
        }
    }

    // Only the low-level insertion API can choose a generation arbitrarily far
    // ahead. Isolate such jumps so one exhausted ID cannot disable every run.
    pub(crate) fn reserve_manual_generation(
        &mut self,
        run: RunId,
        capacity: usize,
    ) -> RuntimeResult<()> {
        if self.manual_generations.contains_key(&run) {
            return Ok(());
        }
        if self.manual_generations.len() >= capacity {
            self.manual_generations
                .retain(|_, g| *g > self.retired_generation);
        }
        if self.manual_generations.len() >= capacity {
            return Err(crate::RuntimeError::ActiveRunCapacityExceeded { capacity });
        }
        self.manual_generations
            .try_reserve(1)
            .map_err(|_| crate::RuntimeError::ActiveRunCapacityExceeded { capacity })
    }

    pub(crate) fn record_manual_generation(&mut self, run: RunId, generation: u64) {
        let limit = self.manual_generations.entry(run).or_default();
        *limit = (*limit).max(generation);
    }
}
