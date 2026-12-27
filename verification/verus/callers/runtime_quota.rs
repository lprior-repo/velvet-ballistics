const CALLS: [&str; 3] = ["account::reserve", "account::release", "account::limit_holds"];

#[path = "crates/vb_runtime/src/quota/checks.rs"]
mod checks {
pub(super) fn checked_global_reservation(
    ledger: &RuntimeQuotaLedger,
    cost: u64,
) -> RuntimeResult<u64> {
    reserve(ledger.global_usage, cost, ledger.global_limit, GLOBAL)
}

pub(super) fn reserve(
    used: u64,
    cost: u64,
    limit: u64,
    resource: &'static str,
) -> RuntimeResult<u64> {
    match account::reserve(used, cost, limit) {
        Reserve::Taken(total) => Ok(total),
        Reserve::Over(requested) => Err(RuntimeError::ResourceQuotaExceeded {
            resource,
            requested,
            available: limit,
        }),
    }
}

pub(super) fn release(used: u64, cost: u64) -> RuntimeResult<u64> {
    account::release(used, cost)
        .ok_or(RuntimeError::ResourceAccountingUnderflow { resource: GLOBAL })
}

pub(super) fn require_limit(used: u64, limit: u64, resource: &'static str) -> RuntimeResult<()> {
    if account::limit_holds(used, limit) {
        Ok(())
    } else {
        Err(RuntimeError::ResourceQuotaExceeded {
            resource,
            requested: used,
            available: limit,
        })
    }
}

pub(super) fn reserve_tenant_cost(
    ledger: &mut RuntimeQuotaLedger,
    tenant: TenantId,
    cost: u64,
) -> RuntimeResult<()> {
    let recorded = ledger
        .tenant_usage
        .tenant_cost_usage(tenant)
        .map_err(map_budget_error)?;
    reserve(recorded, cost, ledger.tenant_limit, TENANT)?;
    ledger
        .tenant_usage
        .record_tenant_cost(tenant, cost)
        .map_err(map_budget_error)
}

}

#[path = "crates/vb_runtime/src/quota.rs"]
mod quota {
impl SharedQuotaLedger {
    pub(crate) fn reserve(&self, tenant: Option<TenantId>, cost: u64) -> RuntimeResult<()> {
        if cost == 0 {
            return Ok(());
        }
        let mut ledger = self.lock();
        let next_global = checked_global_reservation(&ledger, cost)?;
        if let Some(tenant) = tenant {
            reserve_tenant_cost(&mut ledger, tenant, cost)?;
        } else {
            ledger.untenanted_usage =
                checks::reserve(ledger.untenanted_usage, cost, u64::MAX, checks::GLOBAL)?;
        }
        ledger.global_usage = next_global;
        Ok(())
    }

    pub(crate) fn release(&self, tenant: Option<TenantId>, cost: u64) -> RuntimeResult<()> {
        if cost == 0 {
            return Ok(());
        }
        let mut ledger = self.lock();
        let next_global = checks::release(ledger.global_usage, cost)?;
        if let Some(tenant) = tenant {
            ledger
                .tenant_usage
                .release_tenant_cost(tenant, cost)
                .map_err(map_budget_error)?;
        } else {
            ledger.untenanted_usage = checks::release(ledger.untenanted_usage, cost)?;
        }
        ledger.global_usage = next_global;
        Ok(())
    }

    pub(crate) fn set_limits(&self, tenant_limit: u64, global_limit: u64) -> RuntimeResult<()> {
        let mut ledger = self.lock();
        checks::require_limit(ledger.global_usage, global_limit, checks::GLOBAL)?;
        let max_tenant = ledger
            .tenant_usage
            .tenant_entries()
            .iter()
            .map(|(_, cost)| *cost)
            .fold(0_u64, u64::max);
        checks::require_limit(max_tenant, tenant_limit, checks::TENANT)?;
        ledger.tenant_limit = tenant_limit;
        ledger.global_limit = global_limit;
        Ok(())
    }

}
}
