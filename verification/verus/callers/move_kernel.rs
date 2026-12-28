const CALLS: [&str; 6] = ["move_kernel::may_begin", "move_kernel::moved", "move_kernel::is_restored", "move_kernel::to_give_back", "move_kernel::place_for", "move_kernel::holds_depth"];

#[path = "crates/vb_runtime/src/shard/types/migration/queue_commit.rs"]
mod queue_commit {
impl ShardCommandQueue {
    pub(crate) fn transfer_staged_migration(&mut self, source: &mut Self) -> RuntimeResult<()> {
        self.check_migration_commit_start(source)?;
        for _ in 0..source.migration.original_len {
            match source
                .migration
                .stage
                .transfer_front(QueuePush(&self.inner))
            {
                TransferProgress::Accepted => {}
                _ => return Err(migration_invariant("migration_transfer_refused")),
            }
        }
        self.commit_migration_indices(source)
    }

    fn check_migration_commit_start(&self, source: &Self) -> RuntimeResult<()> {
        if !move_kernel::may_begin(
            self.migration_side(),
            source.migration_side(),
            source.migration.fully_staged,
            self.migration.planned_source_len,
        ) {
            return Err(migration_invariant("migration_commit_invariant"));
        }
        check_migration_queue_capacity(
            self.inner.len(),
            source.migration.original_len,
            self.capacity,
        )
    }

    fn commit_migration_indices(&mut self, source: &mut Self) -> RuntimeResult<()> {
        match move_kernel::moved(self.migration_side(), source.migration_side()) {
            Moved::All => {
                self.install_migration_indices(source);
                Ok(())
            }
            Moved::Overflow => Err(migration_invariant("migration_commit_length_overflow")),
            Moved::Lost => Err(migration_invariant("migration_commit_length_mismatch")),
        }
    }

    fn migration_side(&self) -> move_kernel::Side {
        move_kernel::Side {
            fenced: self.migration.fenced,
            original: self.migration.original_len,
            waiting: self.inner.len(),
            staged: self.migration.stage.len(),
        }
    }
}
}

#[path = "crates/vb_runtime/src/shard/types/migration/queue_rollback.rs"]
mod queue_rollback {
impl ShardCommandQueue {
    pub(crate) fn rollback_migration_pair(&mut self, source: &mut Self) -> RuntimeResult<()> {
        if !self.migration.fenced || !source.migration.fenced || !source.migration.fully_staged {
            return Err(migration_invariant("migration_rollback_without_fence"));
        }
        self.prepare_migration_rollback()?;
        let bound = MAX_COMMAND_QUEUE_CAPACITY
            .saturating_mul(2)
            .saturating_add(3);
        for _ in 0..bound {
            let Some(rollback) = self.migration.rollback.as_mut() else {
                return Err(migration_invariant("migration_rollback_state_missing"));
            };
            if rollback.is_complete() {
                return self.finish_migration_pair_restoration(source);
            }
            let progress = rollback.step(
                &mut source.migration.stage,
                &mut self.migration.stage,
                QueuePush(&source.inner),
                QueuePush(&self.inner),
            );
            if progress == TransferProgress::Refused {
                return Err(migration_invariant("migration_rollback_refused"));
            }
        }
        self.finish_migration_pair_restoration(source)
    }

    fn prepare_migration_rollback(&mut self) -> RuntimeResult<()> {
        if self.migration.rollback.is_some() {
            return Ok(());
        }
        for _ in 0..self.inner.len() {
            if self.migration.stage.fill_one(|| self.inner.pop()) != TransferProgress::Accepted {
                return Err(migration_invariant("migration_rollback_staging_refused"));
            }
        }
        self.migration.rollback =
            MigrationRollback::prepare(&self.migration.stage, self.migration.original_len);
        if self.migration.rollback.is_none() {
            return Err(migration_invariant("migration_rollback_prefix_invalid"));
        }
        Ok(())
    }

    fn finish_migration_pair_restoration(&mut self, source: &mut Self) -> RuntimeResult<()> {
        let complete = self
            .migration
            .rollback
            .as_ref()
            .is_some_and(MigrationRollback::is_complete);
        if !complete
            || !move_kernel::is_restored(self.migration_side())
            || !move_kernel::is_restored(source.migration_side())
        {
            return Err(migration_invariant("migration_rollback_incomplete"));
        }
        self.migration.rollback = None;
        self.migration.planned_source_len = None;
        self.migration.fenced = false;
        source.migration.fenced = false;
        Ok(())
    }
}
}

#[path = "crates/vb_runtime/src/shard/types/command_queue_migration.rs"]
mod command_queue_migration {
impl ShardCommandQueue {
    fn finish_migration_restoration(&mut self) -> RuntimeResult<()> {
        if !move_kernel::is_restored(self.migration_side()) {
            return Err(migration_invariant("migration_restore_length_mismatch"));
        }
        self.migration.fenced = false;
        Ok(())
    }
}
}

#[path = "crates/vb_runtime/src/shard/types/migration/rollback_state.rs"]
mod rollback_state {
impl MigrationRollback {
    pub(crate) fn prepare<T>(
        target: &MigrationCustody<T>,
        original_target_len: usize,
    ) -> Option<Self> {
        move_kernel::to_give_back(target.len(), original_target_len)?;
        Some(Self {
            phase: RollbackPhase::TargetPrefix,
            target_original_remaining: original_target_len,
        })
    }
}
}

#[path = "crates/vb_runtime/src/shard/types/migration/queue_plan.rs"]
mod queue_plan {
impl ShardCommandQueue {
    pub(crate) fn restrict_migration_depth(
        &mut self,
        run: RunId,
        depth: Option<u32>,
    ) -> RuntimeResult<()> {
        if !self.migration.fenced || !self.migration.planned_pending.contains_key(&run) {
            return Err(migration_invariant("migration_depth_unknown_run"));
        }
        let Some(limit) = [depth, self.migration.planned_depth.get(&run).copied()]
            .into_iter()
            .flatten()
            .min()
        else {
            return Ok(());
        };
        self.apply_migration_depth(run, limit)
    }

    fn apply_migration_depth(&mut self, run: RunId, limit: u32) -> RuntimeResult<()> {
        let pending = self
            .migration
            .planned_pending
            .get(&run)
            .copied()
            .unwrap_or_default();
        if !move_kernel::holds_depth(pending, limit) {
            return Err(crate::RuntimeError::PerRunQueueDepthExceeded {
                run,
                pending: self.pending_for(run),
                limit,
            });
        }
        replace_or_insert_planned_depth(&mut self.migration.planned_depth, run, limit);
        Ok(())
    }
}
}

#[path = "crates/vb_runtime/src/runtime/tick.rs"]
mod tick {
impl Runtime {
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
}
}
