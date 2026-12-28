const CALLS: [&str; 2] = ["run_table::held", "run_table::has_room"];

#[path = "crates/vb_runtime/src/shard/impl_parts/chunk_001/queue.rs"]
mod queue {
impl Shard {
    pub fn active_run_count(&self) -> usize {
        crate::shard::run_table::held(self.runs.len(), self.run_aggregate.checked_out_len())
    }

}
}

#[path = "crates/vb_runtime/src/shard/impl_parts/chunk_001/run_slots.rs"]
mod run_slots {
impl Shard {
    fn reserve_index_map_slot<T>(
        slots: &mut IndexMap<RunId, T>,
        run_id: RunId,
        capacity: usize,
    ) -> RuntimeResult<()> {
        if slots.contains_key(&run_id) {
            return Ok(());
        }
        if !crate::shard::run_table::has_room(slots.len(), capacity) {
            return Err(Self::run_capacity_error(capacity));
        }
        slots
            .try_reserve(1)
            .map_err(|_| Self::run_capacity_error(capacity))
    }

}
}

#[path = "crates/vb_runtime/src/shard/types/run_aggregate.rs"]
mod run_aggregate {
impl RunAggregate {
    pub(crate) fn reserve_runtime_state_slot(
        &mut self,
        run: RunId,
        capacity: usize,
    ) -> RuntimeResult<()> {
        if self.runtime_states.contains_key(&run) {
            return Ok(());
        }
        if !crate::shard::run_table::has_room(self.runtime_states.len(), capacity) {
            return Err(crate::RuntimeError::ActiveRunCapacityExceeded { capacity });
        }
        self.runtime_states
            .try_reserve(1)
            .map_err(|_| crate::RuntimeError::ActiveRunCapacityExceeded { capacity })
    }

    pub(crate) fn reserve_checked_out_slot(
        &mut self,
        run: RunId,
        capacity: usize,
    ) -> RuntimeResult<()> {
        if self.checked_out_contains(run) {
            return Ok(());
        }
        if !crate::shard::run_table::has_room(self.checked_out_runs.len(), capacity) {
            return Err(crate::RuntimeError::ActiveRunCapacityExceeded { capacity });
        }
        self.checked_out_runs
            .try_reserve(1)
            .map_err(|_| crate::RuntimeError::ActiveRunCapacityExceeded { capacity })
    }

}
}

#[path = "crates/vb_runtime/src/shard/types/run_aggregate_terminal.rs"]
mod run_aggregate_terminal {
impl RunAggregate {
    pub(crate) fn reserve_terminal_insert_slot(
        &mut self,
        run: RunId,
        capacity: usize,
    ) -> RuntimeResult<()> {
        if self.terminal_runs.contains(&run) {
            return Ok(());
        }
        if capacity == 0 {
            return Err(crate::RuntimeError::ActiveRunCapacityExceeded { capacity });
        }
        if !crate::shard::run_table::has_room(self.terminal_runs.len(), capacity) {
            return Ok(());
        }
        self.terminal_runs
            .try_reserve(1)
            .map_err(|_| crate::RuntimeError::ActiveRunCapacityExceeded { capacity })
    }

    fn reserve_terminal_slot(&mut self, run: RunId, capacity: usize) -> RuntimeResult<()> {
        if self.terminal_runs.contains(&run) {
            return Ok(());
        }
        if capacity == 0 {
            return Err(crate::RuntimeError::ActiveRunCapacityExceeded { capacity });
        }
        if !crate::shard::run_table::has_room(self.terminal_runs.len(), capacity) {
            let evicted = self.terminal_runs.iter().next().copied();
            if let Some(evicted) = evicted {
                let _removed = self.terminal_runs.shift_remove(&evicted);
            }
        }
        self.terminal_runs
            .try_reserve(1)
            .map_err(|_| crate::RuntimeError::ActiveRunCapacityExceeded { capacity })
    }

    pub(crate) fn reserve_pending_action_slot(
        &mut self,
        run: RunId,
        capacity: usize,
    ) -> RuntimeResult<()> {
        if self.pending_actions.contains_key(&run) {
            return Ok(());
        }
        if !crate::shard::run_table::has_room(self.pending_actions.len(), capacity) {
            return Err(crate::RuntimeError::ActiveRunCapacityExceeded { capacity });
        }
        self.pending_actions
            .try_reserve(1)
            .map_err(|_| crate::RuntimeError::ActiveRunCapacityExceeded { capacity })
    }

}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/owned_activation.rs"]
mod owned_activation {
impl Shard {
    fn validate_owned_activation_capacity(&self, run: RunId) -> RuntimeResult<()> {
        if self.policy != RuntimePolicy::Strict {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "owned_activation_strict_only",
            });
        }
        if self.journal.durability_profile() != Some(vb_storage::DurabilityProfile::Strict) {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "owned_activation_requires_strict_journal",
            });
        }
        if self.control.shutting_down {
            return Err(RuntimeError::ShutdownInProgress);
        }
        if self.run_state_contains(run)
            || self.checked_out_run_contains(run)
            || self.runtime_state_get(run).is_some()
            || self.terminal_runs_contains(run)
        {
            return Err(RuntimeError::RunAlreadyExists);
        }
        if !crate::shard::run_table::has_room(self.active_run_count(), self.max_active_runs) {
            return Err(RuntimeError::ActiveRunCapacityExceeded {
                capacity: self.max_active_runs,
            });
        }
        self.journal.probe()
    }

}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_001/submit_phases.rs"]
mod submit_phases {
fn validate_capacity(shard: &Shard, run: RunId) -> RuntimeResult<()> {
    if shard.run_state_contains(run) {
        return Err(RuntimeError::RunAlreadyExists);
    }
    if !crate::shard::run_table::has_room(shard.active_run_count(), shard.max_active_runs) {
        return Err(RuntimeError::ActiveRunCapacityExceeded {
            capacity: shard.max_active_runs,
        });
    }
    Ok(())
}

}

#[path = "crates/vb_runtime/src/runtime/startup_recovery.rs"]
mod startup_recovery {
impl Runtime {
    pub fn has_place_for(&self, run: RunId) -> RuntimeResult<bool> {
        let shard = self.shard_for(run)?;
        Ok(crate::shard::run_table::has_room(
            shard.active_run_count(),
            shard.max_active_runs,
        ))
    }

}
}

#[path = "crates/vb_runtime/src/shard/run_failure.rs"]
mod run_failure {
impl Shard {
    fn record_retry_withheld(&mut self, run: RunId, reason: RetryWithheld) {
        let reasons = &mut self.control.retry_withheld;
        if !super::run_table::has_room(reasons.len(), self.max_active_runs)
            && !reasons.contains_key(&run)
        {
            let _oldest = reasons.shift_remove_index(0);
        }
        reasons.insert(run, reason);
    }

}
}
