impl Runtime {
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
