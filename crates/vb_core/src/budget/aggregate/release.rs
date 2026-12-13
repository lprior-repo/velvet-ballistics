use super::{AggregateBudgetError, ShardUsageSnapshot};
use crate::ids::TenantId;

impl ShardUsageSnapshot {
    pub fn release_tenant_cost(
        &mut self,
        tenant: TenantId,
        cost: u64,
    ) -> Result<(), AggregateBudgetError> {
        let mut entries: Vec<(TenantId, u64)> = self.tenant_costs.to_vec();
        let Some(recorded) = entries
            .iter_mut()
            .find_map(|(entry_tenant, recorded)| (*entry_tenant == tenant).then_some(recorded))
        else {
            return Err(AggregateBudgetError::Underflow {
                resource: "tenant_quota_cost_units",
            });
        };
        let recorded_value = *recorded;
        let next = recorded_value
            .checked_sub(cost)
            .ok_or(AggregateBudgetError::Underflow {
                resource: "tenant_quota_cost_units",
            })?;
        *recorded = next;
        if next == 0 {
            entries.retain(|(entry_tenant, _)| *entry_tenant != tenant);
        }
        self.tenant_costs = entries.into_boxed_slice();
        Ok(())
    }
}
