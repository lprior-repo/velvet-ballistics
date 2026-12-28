const CALLS: [&str; 4] = [
    "generation_floor::raise",
    "generation_floor::of_run",
    "generation_floor::retire",
    "generation_floor::still_counts",
];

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
impl RunAggregate {
    pub(crate) fn retired_generation(&self, run: RunId) -> u64 {
        super::generation_floor::of_run(
            self.manual_generations.get(&run).copied(),
            self.retired_generation,
        )
    }

    fn retire_generation(&mut self, run: RunId, generation: u64) {
        let own = self.manual_generations.get_mut(&run);
        let (raised, shared) = super::generation_floor::retire(
            own.as_deref().copied(),
            self.retired_generation,
            generation,
        );
        if let (Some(own), Some(raised)) = (own, raised) {
            *own = raised;
        }
        self.retired_generation = shared;
    }

    pub(crate) fn reserve_manual_generation(
        &mut self,
        run: RunId,
        capacity: usize,
    ) -> RuntimeResult<()> {
        if self.manual_generations.contains_key(&run) {
            return Ok(());
        }
        if self.manual_generations.len() >= capacity {
            self.manual_generations.retain(|_, own| {
                super::generation_floor::still_counts(*own, self.retired_generation)
            });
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
        *limit = super::generation_floor::raise(*limit, generation);
    }

}
}

#[path = "crates/vb_runtime/src/shard/types/run_aggregate_terminal.rs"]
mod run_aggregate_terminal {
impl RunAggregate {
    pub(crate) fn pending_timer_insert(
        &mut self,
        runs: &IndexMap<RunId, RunState>,
        capacity: usize,
        run: RunId,
        timer: PendingTimer,
    ) -> RuntimeResult<Option<PendingTimer>> {
        if !self.run_is_live_for_boundary(runs, run) {
            return Err(crate::RuntimeError::RunNotFound);
        }
        self.reserve_pending_timer_slot(run, capacity)?;
        let previous = self.pending_timer_wheel.insert(run, timer, capacity)?;
        if let Some(old) = previous
            && old.generation != timer.generation
        {
            self.retire_generation(run, old.generation);
        }
        if let Some(manual) = self.manual_generations.get_mut(&run) {
            *manual = super::generation_floor::raise(*manual, timer.generation);
        }
        Ok(previous)
    }

    pub(crate) fn pending_timer_remove(&mut self, run: RunId) -> Option<PendingTimer> {
        let timer = self.pending_timer_wheel.remove(run)?;
        self.retire_generation(run, timer.generation);
        Some(timer)
    }

    pub(crate) fn pending_timer_clear(&mut self) {
        let highest = self
            .pending_timer_wheel
            .highest_generation(&self.manual_generations);
        self.retired_generation = super::generation_floor::raise(self.retired_generation, highest);
        self.pending_timer_wheel.clear();
    }

}
}

#[path = "crates/vb_runtime/src/shard/fixed_timers.rs"]
mod fixed_timers {
impl AdmittedTimers {
    pub(crate) fn highest_generation(&self, manual: &indexmap::IndexMap<RunId, u64>) -> u64 {
        self.entries
            .iter()
            .take(self.len)
            .flatten()
            .filter(|entry| !manual.contains_key(&entry.run))
            .map(|entry| entry.generation)
            .max()
            .unwrap_or(0)
    }

}
}

#[path = "crates/vb_runtime/src/shard/impl_parts/chunk_001/pending.rs"]
mod pending {
impl Shard {
    pub fn pending_timer_insert(
        &mut self,
        run_id: RunId,
        timer: PendingTimer,
    ) -> RuntimeResult<Option<PendingTimer>> {
        if !self
            .run_aggregate
            .run_is_live_for_boundary(&self.runs, run_id)
        {
            return Err(RuntimeError::RunNotFound);
        }
        let jump = self
            .next_pending_timer_generation(run_id)
            .is_some_and(|next| timer.generation > next);
        if jump {
            self.run_aggregate
                .reserve_manual_generation(run_id, self.max_active_runs)?;
        }
        let old = self.install_scheduled_timer(run_id, timer)?;
        if jump {
            self.run_aggregate
                .record_manual_generation(run_id, timer.generation);
        }
        Ok(old)
    }

}
}
