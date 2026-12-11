//! Admission checks for the shared quota ledger.

use vb_core::budget::AggregateBudgetError;
use vb_core::ids::TenantId;

use super::RuntimeQuotaLedger;
use crate::{RuntimeError, RuntimeResult};

pub(super) fn checked_global_reservation(
    ledger: &RuntimeQuotaLedger,
    cost: u64,
) -> RuntimeResult<u64> {
    let next =
        ledger
            .global_usage
            .checked_add(cost)
            .ok_or(RuntimeError::ResourceQuotaExceeded {
                resource: "global_quota_cost_units",
                requested: u64::MAX,
                available: ledger.global_limit,
            })?;
    if next > ledger.global_limit {
        return Err(RuntimeError::ResourceQuotaExceeded {
            resource: "global_quota_cost_units",
            requested: next,
            available: ledger.global_limit,
        });
    }
    Ok(next)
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
    checked_tenant_reservation(recorded, ledger.tenant_limit, cost)?;
    ledger
        .tenant_usage
        .record_tenant_cost(tenant, cost)
        .map_err(map_budget_error)
}

fn checked_tenant_reservation(recorded: u64, limit: u64, cost: u64) -> RuntimeResult<()> {
    let next = recorded
        .checked_add(cost)
        .ok_or(RuntimeError::ResourceQuotaExceeded {
            resource: "tenant_quota_cost_units",
            requested: u64::MAX,
            available: limit,
        })?;
    if next > limit {
        return Err(RuntimeError::ResourceQuotaExceeded {
            resource: "tenant_quota_cost_units",
            requested: next,
            available: limit,
        });
    }
    Ok(())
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
