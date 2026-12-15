impl Runtime {
    /// Install a local ceiling on a zero-based shard. Configure each shard
    /// before recovery or submission. Limits are not persisted in the journal.
    /// Queued commands use the ceiling in effect when the shard admits them.
    /// A limit below current reservations is rejected without changing policy.
    pub fn set_shard_aggregate_capacity(
        &mut self,
        shard: u32,
        capacity: vb_core::AggregateResourceCapacity,
    ) -> RuntimeResult<()> {
        let index = usize::try_from(shard).map_err(|_| RuntimeError::ShardNotFound { shard })?;
        self.shards
            .get_mut(index)
            .ok_or(RuntimeError::ShardNotFound { shard })?
            .set_aggregate_capacity(capacity)
    }

    /// Snapshot a shard's live reservations and local limits without ticking it.
    pub fn shard_status(&self, shard: u32) -> RuntimeResult<crate::shard::ShardStatus> {
        let index = usize::try_from(shard).map_err(|_| RuntimeError::ShardNotFound { shard })?;
        self.shards
            .get(index)
            .map(Shard::status)
            .ok_or(RuntimeError::ShardNotFound { shard })
    }

    pub fn set_resource_quotas(
        &mut self,
        tenant_quota_cost_units: u64,
        global_quota_cost_units: u64,
    ) -> RuntimeResult<()> {
        self.quota
            .set_limits(tenant_quota_cost_units, global_quota_cost_units)
    }

    #[must_use]
    pub fn usage_snapshot(&self) -> RuntimeQuotaUsage {
        self.quota.usage()
    }

    #[must_use]
    pub fn global_cost_usage(&self) -> u64 {
        self.quota.global_usage()
    }
}
