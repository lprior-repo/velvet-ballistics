impl Runtime {
    pub fn shutdown_graceful(&mut self) -> Result<ShutdownReport, ShutdownFailure> {
        shutdown::shutdown(self)
    }

    fn shard_index(&self, run: RunId) -> usize {
        Self::home_index(run, self.shard_count)
    }

    pub(crate) fn home_index(run: RunId, shard_count: usize) -> usize {
        let hash = run.get();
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

    fn shard_for(&self, run: RunId) -> Result<&Shard, RuntimeError> {
        match self.shard_for_run(run) {
            Ok(shard) => Ok(shard),
            Err(_) => {
                let index = self
                    .pending_route_index(run)?
                    .unwrap_or_else(|| self.shard_index(run));
                self.shards.get(index).ok_or(RuntimeError::RunNotFound)
            }
        }
    }

    fn shard_for_mut(&mut self, run: RunId) -> Result<&mut Shard, RuntimeError> {
        let owner_index = self
            .shards
            .iter()
            .position(|shard| shard.run_state_contains(run) || shard.terminal_runs_contains(run));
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

    fn pending_route_index(&self, run: RunId) -> Result<Option<usize>, RuntimeError> {
        let mut owner = None;
        for (index, shard) in self.shards.iter().enumerate() {
            if shard.command_queue.pending_for(run) > 0 {
                if owner.is_some() {
                    return Err(RuntimeError::UnsupportedOperation {
                        operation: "migration_pending_owner_ambiguous",
                    });
                }
                owner = Some(index);
            }
        }
        Ok(owner)
    }

    // Prefer home even if another shard also reports the run. After a
    // migration the first non-home owner wins. Never route an absent run.
    pub(crate) fn owner_index<T>(
        shards: &[T],
        home: usize,
        owns: impl Fn(&T) -> bool,
    ) -> RuntimeResult<usize> {
        if shards.get(home).is_some_and(&owns) {
            return Ok(home);
        }
        shards
            .iter()
            .enumerate()
            .find(|(index, shard)| *index != home && owns(shard))
            .map(|(index, _)| index)
            .ok_or(RuntimeError::RunNotFound)
    }

    fn run_owner_index(&self, run: RunId) -> RuntimeResult<usize> {
        Self::owner_index(&self.shards, self.shard_index(run), |shard| {
            shard.run_state_contains(run) || shard.terminal_runs_contains(run)
        })
    }

    fn shard_for_run(&self, run: RunId) -> Result<&Shard, RuntimeError> {
        let owner = self.run_owner_index(run)?;
        self.shards.get(owner).ok_or(RuntimeError::RunNotFound)
    }

    fn shard_for_run_mut(&mut self, run: RunId) -> Result<&mut Shard, RuntimeError> {
        let owner = self.run_owner_index(run)?;
        self.shards.get_mut(owner).ok_or(RuntimeError::RunNotFound)
    }
}
