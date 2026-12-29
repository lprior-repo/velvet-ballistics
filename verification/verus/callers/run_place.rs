const CALLS: [&str; 4] = ["run_place::is_live", "run_place::is_free", "run_place::belongs_here", ".has_or_had_run"];

#[path = "crates/vb_runtime/src/shard/impl_parts/chunk_001/run_admission.rs"]
mod run_admission {
impl Shard {
    pub(crate) fn run_state_insert(
        &mut self,
        run_id: RunId,
        state: RunState,
    ) -> RuntimeResult<Option<RunState>> {
        let places = self.run_places(run_id);
        if places.ended || places.held {
            return Err(RuntimeError::RunAlreadyExists);
        }
        if !crate::shard::helpers::run_place::is_live(places) {
            return Err(RuntimeError::RunNotFound);
        }
        self.reserve_run_state_slot(run_id)?;
        let previous = self.runs.insert(run_id, state);
        self.run_aggregate.checked_out_remove(run_id);
        Ok(previous)
    }

    pub(crate) fn run_places(&self, run: RunId) -> crate::shard::helpers::run_place::Places {
        crate::shard::helpers::run_place::Places {
            held: self.run_state_contains(run),
            out: self.checked_out_run_contains(run),
            tracked: self.runtime_state_get(run).is_some(),
            ended: self.terminal_runs_contains(run),
        }
    }

    pub(crate) fn owns_run(&self, run: RunId) -> bool {
        crate::shard::helpers::run_place::is_live(self.run_places(run))
    }

    pub(crate) fn has_or_had_run(&self, run: RunId) -> bool {
        crate::shard::helpers::run_place::belongs_here(
            self.run_state_contains(run),
            self.terminal_runs_contains(run),
        )
    }

    fn validate_new_active_run(
        &self,
        run_id: RunId,
        runtime_state: RuntimeState,
    ) -> RuntimeResult<()> {
        if runtime_state == RuntimeState::Failed {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "runtime_state_failed_terminal_split",
            });
        }
        if !crate::shard::helpers::run_place::is_free(self.run_places(run_id)) {
            return Err(RuntimeError::RunAlreadyExists);
        }
        Ok(())
    }
}
}

#[path = "crates/vb_runtime/src/shard/impl_parts/chunk_001/migration_preflight.rs"]
mod migration_preflight {
impl Shard {
    pub(crate) fn require_migration_source_unowned(
        &self,
        command: &ShardCommand,
    ) -> RuntimeResult<()> {
        if command.run_id().is_some_and(|run| {
            !crate::shard::helpers::run_place::is_free(self.run_places(run))
                || self.charged_quotas.contains_key(&run)
        }) {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "migrate_source_run_owned",
            });
        }
        Ok(())
    }
}
}

#[path = "crates/vb_runtime/src/shard/impl_parts/chunk_001/dispatch_delivery.rs"]
mod dispatch_delivery {
impl Shard {
    pub(crate) fn knows_run(&self, run: RunId) -> bool {
        self.has_or_had_run(run) || self.command_queue.pending_for(run) > 0
    }
}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/owned_activation.rs"]
mod owned_activation {
impl Shard {
    fn release_unowned_owned_activation_after_drive_failure(
        &mut self,
        run: RunId,
    ) -> RuntimeResult<()> {
        if self.owns_run(run) {
            return Ok(());
        }
        self.release_admission_quota(run)?;
        self.discard_journal_sequence(run);
        Ok(())
    }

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
        if !crate::shard::helpers::run_place::is_free(self.run_places(run)) {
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

fn release_unowned_submission_after_drive_failure(
    shard: &mut Shard,
    run: RunId,
) -> RuntimeResult<()> {
    if shard.owns_run(run) {
        return Ok(());
    }
    shard.release_admission_quota(run)?;
    shard.discard_journal_sequence(run);
    Ok(())
}
}

#[path = "crates/vb_runtime/src/runtime/home.rs"]
mod home {
pub(crate) fn home_index(hash: u64, shard_count: usize) -> usize {
    let Ok(count) = u64::try_from(shard_count) else {
        return 0;
    };
    let Some(remainder) = hash.checked_rem(count) else {
        return 0;
    };
    let Ok(index) = usize::try_from(remainder) else {
        return 0;
    };
    index
}
}

#[path = "crates/vb_runtime/src/runtime/shutdown_shard.rs"]
mod shutdown_shard {
impl Runtime {
    fn shard_index(&self, run: RunId) -> usize {
        home::home_index(run.get(), self.shard_count)
    }

    fn shard_for_mut(&mut self, run: RunId) -> Result<&mut Shard, RuntimeError> {
        let owner_index = self
            .shards
            .iter()
            .position(|shard| shard.has_or_had_run(run));
        let owner_index = match owner_index {
            Some(index) => index,
            None => self
                .pending_route_index(run)?
                .unwrap_or_else(|| self.shard_index(run)),
        };
        self.shards
            .get_mut(owner_index)
            .ok_or(RuntimeError::RunNotFound)
    }

    fn shard_for_run(&self, run: RunId) -> Result<&Shard, RuntimeError> {
        let home_index = self.shard_index(run);
        if let Some(shard) = self.shards.get(home_index)
            && shard.has_or_had_run(run)
        {
            return Ok(shard);
        }
        self.shards
            .iter()
            .enumerate()
            .find(|(idx, shard)| *idx != home_index && shard.has_or_had_run(run))
            .map(|(_, shard)| shard)
            .ok_or(RuntimeError::RunNotFound)
    }

    fn shard_for_run_mut(&mut self, run: RunId) -> Result<&mut Shard, RuntimeError> {
        let home_index = self.shard_index(run);
        let owner_index = {
            if let Some(shard) = self.shards.get(home_index)
                && shard.has_or_had_run(run)
            {
                home_index
            } else {
                self.shards
                    .iter()
                    .position(|shard| shard.has_or_had_run(run))
                    .ok_or(RuntimeError::RunNotFound)?
            }
        };
        self.shards
            .get_mut(owner_index)
            .ok_or(RuntimeError::RunNotFound)
    }
}
}
