impl Runtime {
    pub fn inspect_run(&self, run: RunId, correlation: u64) -> RuntimeResult<()> {
        let shard = self.shard_for(run)?;
        shard.enqueue(ShardCommand::Inspect { run, correlation })
    }

    pub fn snapshot_run(&self, run: RunId, correlation: u64) -> RuntimeResult<InspectResponse> {
        let shard = self.shard_for(run)?;
        Ok(shard.snapshot_run(run, correlation))
    }

    #[must_use]
    pub fn pending_boundary_snapshot(
        &self,
        max_items_per_shard: usize,
    ) -> RuntimePendingBoundarySnapshot {
        let mut shards = Vec::with_capacity(self.shards.len());
        let mut totals = RuntimePendingBoundaryTotals::default();
        for (index, shard) in self.shards.iter().enumerate() {
            let snapshot =
                shard.pending_boundary_snapshot(shard_id_from_index(index), max_items_per_shard);
            totals.add_shard(&snapshot);
            shards.push(snapshot);
        }
        RuntimePendingBoundarySnapshot::new(shards.into_boxed_slice(), totals)
    }

    pub fn tick_all(&mut self) -> RuntimeResult<bool> {
        let mut alive = true;
        for shard in &mut self.shards {
            if !shard.tick()? {
                alive = false;
            }
        }
        Ok(alive)
    }

    fn preflight_observed_slots(
        slots: &mut [completion_observation::CompletionObservationSlot],
        required: usize,
    ) -> Result<
        &mut [completion_observation::CompletionObservationSlot],
        completion_observation::ObservationPreflightError,
    > {
        use completion_observation::ObservationPreflightError;

        let provided = slots.len();
        let required_slots = slots
            .get_mut(..required)
            .ok_or(ObservationPreflightError::BufferTooShort { required, provided })?;
        for (index, slot) in required_slots.iter().enumerate() {
            if slot.first.is_some() || slot.conflict {
                return Err(ObservationPreflightError::SlotNotEmpty { index });
            }
        }
        Ok(required_slots)
    }

    fn tick_observed_shards(
        &mut self,
        slots: &mut [completion_observation::CompletionObservationSlot],
    ) -> completion_observation::ObservedTickOutcome {
        use completion_observation::{ObservationConflict, ObservedTickOutcome};

        let mut alive = true;
        let mut observation = Ok(());
        for (shard, slot) in self.shards.iter_mut().zip(slots.iter_mut()) {
            let (execution, captured) = shard.tick_observed();
            *slot = captured;
            if slot.conflict {
                observation = Err(ObservationConflict::MultipleCompletions);
            }
            match execution {
                Ok(shard_alive) => alive &= shard_alive,
                Err(error) => {
                    return ObservedTickOutcome {
                        execution: Err(error),
                        observation,
                    };
                }
            }
        }
        ObservedTickOutcome {
            execution: Ok(alive),
            observation,
        }
    }

    pub fn tick_all_observed(
        &mut self,
        slots: &mut [completion_observation::CompletionObservationSlot],
    ) -> Result<
        completion_observation::ObservedTickOutcome,
        completion_observation::ObservationPreflightError,
    > {
        let required = self.shards.len();
        let required_slots = Self::preflight_observed_slots(slots, required)?;
        Ok(self.tick_observed_shards(required_slots))
    }

    pub fn tick_shard(
        &mut self,
        shard_index: u32,
        directive: ShardDirective,
    ) -> RuntimeResult<bool> {
        let shard_index_usize = usize::try_from(shard_index)
            .map_err(|_| RuntimeError::ShardNotFound { shard: shard_index })?;
        tick_validated_shard(self, shard_index_usize, shard_index, directive)
    }

    fn migrate_shard(&mut self, source_idx: usize, target: u32) -> RuntimeResult<bool> {
        let target_idx =
            usize::try_from(target).map_err(|_| RuntimeError::ShardNotFound { shard: target })?;
        let source_id =
            u32::try_from(source_idx).map_err(|_| RuntimeError::ShardNotFound { shard: target })?;
        use crate::shard::types::move_kernel::{Target, place_for};
        match place_for(source_idx, target_idx, self.shards.len()) {
            Target::Other => {}
            Target::Itself => return Err(RuntimeError::MigrateSelf),
            Target::Missing => return Err(RuntimeError::ShardNotFound { shard: target }),
        }
        let (source, target_shard) = self
            .migration_shard_pair(source_idx, target_idx)
            .ok_or(RuntimeError::ShardNotFound { shard: source_id })?;
        source.transfer_pending_commands_to(target_shard)?;
        Ok(source.active_run_count() > 0 || !source.command_queue.is_empty())
    }

    fn migration_shard_pair(
        &mut self,
        source: usize,
        target: usize,
    ) -> Option<(&mut Shard, &mut Shard)> {
        if source == target {
            return None;
        }
        let (low, high) = self.shards.split_at_mut_checked(source.max(target))?;
        if source < target {
            low.get_mut(source).zip(high.first_mut())
        } else {
            high.first_mut().zip(low.get_mut(target))
        }
    }
}

fn tick_validated_shard(
    runtime: &mut Runtime,
    shard_index: usize,
    shard_id: u32,
    directive: ShardDirective,
) -> RuntimeResult<bool> {
    validate_tick_target(runtime, shard_index, shard_id)?;
    apply_shard_directive(runtime, shard_index, shard_id, directive)
}

fn validate_tick_target(runtime: &Runtime, shard_index: usize, shard_id: u32) -> RuntimeResult<()> {
    if runtime.shards.get(shard_index).is_some() {
        Ok(())
    } else {
        Err(RuntimeError::ShardNotFound { shard: shard_id })
    }
}

fn apply_shard_directive(
    runtime: &mut Runtime,
    shard_index: usize,
    shard_id: u32,
    directive: ShardDirective,
) -> RuntimeResult<bool> {
    match directive {
        ShardDirective::Continue => tick_shard_continue(runtime, shard_index, shard_id),
        ShardDirective::Suspend => {
            Ok(true)
        }
        ShardDirective::Migrate { target } => runtime.migrate_shard(shard_index, target),
        ShardDirective::Shutdown => tick_shard_shutdown(runtime, shard_index, shard_id),
        ShardDirective::Cancel => Err(RuntimeError::UnsupportedOperation {
            operation: "tick_shard_cancel",
        }),
        ShardDirective::Barrier => Err(RuntimeError::UnsupportedOperation {
            operation: "tick_shard_barrier",
        }),
    }
}

fn tick_shard_continue(
    runtime: &mut Runtime,
    shard_index: usize,
    shard_id: u32,
) -> RuntimeResult<bool> {
    runtime
        .shards
        .get_mut(shard_index)
        .ok_or(RuntimeError::ShardNotFound { shard: shard_id })?
        .tick()
}

fn tick_shard_shutdown(
    runtime: &mut Runtime,
    shard_index: usize,
    shard_id: u32,
) -> RuntimeResult<bool> {
    let shard = runtime
        .shards
        .get_mut(shard_index)
        .ok_or(RuntimeError::ShardNotFound { shard: shard_id })?;
    shard.drain_pending_and_shutdown()?;
    Ok(false)
}

#[cfg(all(test, not(kani)))]
mod number_tests {
    include!("number_tests.rs");
}
