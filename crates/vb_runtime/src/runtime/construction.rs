impl Runtime {
    pub fn set_available_secret_names(&mut self, names: Box<[Box<str>]>) {
        let names: std::sync::Arc<[Box<str>]> = names.into();
        for shard in &mut self.shards {
            shard.set_available_secret_names(names.clone());
        }
    }

    pub fn new(
        shard_count: NonZeroUsize,
        config: ShardConfig,
        journal: SharedRuntimeJournal,
    ) -> RuntimeResult<Self> {
        crate::shard::impl_::validate_command_queue_capacity(config.command_queue_capacity)?;
        let count = shard_count.get();
        let quota = crate::quota::SharedQuotaLedger::new();
        let mut shards = Self::build_shards(shard_count, config, &journal, &quota)?;
        let queries = crate::queries::RuntimeQueries::new();
        for shard in &mut shards {
            shard.trace_ring_mut().outcomes = queries.outcomes.clone();
        }
        Ok(Self {
            shards,
            shard_count: count,
            journal,
            policy: config.policy,
            live_policy: crate::policy::LivePolicy::new(),
            quota,
            queries,
        })
    }

    fn build_shards(
        shard_count: NonZeroUsize,
        config: ShardConfig,
        journal: &SharedRuntimeJournal,
        quota: &crate::quota::SharedQuotaLedger,
    ) -> RuntimeResult<Vec<Shard>> {
        let mut shards = Vec::new();
        shards.try_reserve_exact(shard_count.get()).map_err(|_| {
            RuntimeError::ShardAllocationFailed {
                requested: shard_count.get(),
            }
        })?;
        let mut index = 0usize;
        while index < shard_count.get() {
            let mut shard =
                Shard::new_with_journal_and_quota(config, journal.clone(), quota.clone())?;
            shard.partition_timer_generations(index, shard_count)?;
            shards.push(shard);
            index = index.saturating_add(1);
        }
        Ok(shards)
    }

    pub fn new_for_tests_and_benchmarks_only(
        shard_count: NonZeroUsize,
        config: ShardConfig,
    ) -> RuntimeResult<Self> {
        Self::new(
            shard_count,
            config,
            crate::journal::VolatileRuntimeJournal::shared(),
        )
    }

    pub fn configure_live_policy(
        &mut self,
        digest: vb_core::policy::PolicyDigest,
        rule: vb_core::policy::PolicyRule,
    ) -> RuntimeResult<()> {
        self.configure_live_policy_helper(digest, rule);
        Ok(())
    }

    pub fn activate_emergency_deny(&mut self) -> RuntimeResult<()> {
        self.activate_emergency_deny_helper()
    }
}
