use crate::shard::types::index_plan::move_kernel::Moved;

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

    fn install_migration_indices(&mut self, source: &mut Self) {
        core::mem::swap(
            &mut *Self::lock_or_recover(&self.pending),
            &mut self.migration.planned_pending,
        );
        core::mem::swap(
            &mut *Self::lock_or_recover(&self.admitted_depth),
            &mut self.migration.planned_depth,
        );
        core::mem::swap(
            &mut *Self::lock_or_recover(&self.pending_submissions),
            &mut self.migration.planned_submissions,
        );
        Self::lock_or_recover(&source.pending).clear();
        Self::lock_or_recover(&source.admitted_depth).clear();
        Self::lock_or_recover(&source.pending_submissions).clear();
        self.migration.fenced = false;
        source.migration.fenced = false;
        self.migration.planned_source_len = None;
    }
}
