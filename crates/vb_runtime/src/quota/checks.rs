use vb_core::budget::AggregateBudgetError;
use vb_core::ids::TenantId;

use super::RuntimeQuotaLedger;
use super::account::{self, Reserve};
use crate::{RuntimeError, RuntimeResult};

pub(super) const GLOBAL: &str = "global_quota_cost_units";
pub(super) const TENANT: &str = "tenant_quota_cost_units";

pub(super) fn checked_global_reservation(
    ledger: &RuntimeQuotaLedger,
    cost: u64,
) -> RuntimeResult<u64> {
    reserve(ledger.global_usage, cost, ledger.global_limit, GLOBAL)
}

/// The use after one more reservation, or the refusal that names the resource.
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

/// Refuses a limit that the present use already passes.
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

pub(super) fn map_budget_error(error: AggregateBudgetError) -> RuntimeError {
    match error {
        AggregateBudgetError::PolicyExceeded {
            resource,
            actual,
            limit,
        } => RuntimeError::ResourceQuotaExceeded {
            resource,
            requested: actual,
            available: limit,
        },
        _ => RuntimeError::ResourceAccountingUnderflow {
            resource: "quota_ledger",
        },
    }
}
