#![forbid(unsafe_code)]

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use vb_core::budget::ShardUsageSnapshot;
use vb_core::ids::TenantId;

use crate::{RuntimeError, RuntimeResult};

#[derive(Debug)]
pub(crate) struct SharedQuotaLedger {
    inner: Arc<Mutex<RuntimeQuotaLedger>>,
}

impl Clone for SharedQuotaLedger {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl Default for SharedQuotaLedger {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug)]
struct RuntimeQuotaLedger {
    tenant_usage: ShardUsageSnapshot,
    untenanted_usage: u64,
    global_usage: u64,
    tenant_limit: u64,
    global_limit: u64,
}

impl SharedQuotaLedger {
    pub(crate) fn shares_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }

    pub(crate) fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(RuntimeQuotaLedger {
                tenant_usage: ShardUsageSnapshot::default(),
                untenanted_usage: 0,
                global_usage: 0,
                tenant_limit: u64::MAX,
                global_limit: u64::MAX,
            })),
        }
    }

    fn lock(&self) -> MutexGuard<'_, RuntimeQuotaLedger> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn reserve(&self, tenant: Option<TenantId>, cost: u64) -> RuntimeResult<()> {
        if cost == 0 {
            return Ok(());
        }
        let mut ledger = self.lock();
        let next_global = checked_global_reservation(&ledger, cost)?;
        if let Some(tenant) = tenant {
            reserve_tenant_cost(&mut ledger, tenant, cost)?;
        } else {
            let next_untenanted = ledger.untenanted_usage.checked_add(cost).ok_or(
                RuntimeError::ResourceQuotaExceeded {
                    resource: "global_quota_cost_units",
                    requested: u64::MAX,
                    available: ledger.global_limit,
                },
            )?;
            ledger.untenanted_usage = next_untenanted;
        }
        ledger.global_usage = next_global;
        Ok(())
    }

    pub(crate) fn release(&self, tenant: Option<TenantId>, cost: u64) -> RuntimeResult<()> {
        if cost == 0 {
            return Ok(());
        }
        let mut ledger = self.lock();
        let next_global = ledger.global_usage.checked_sub(cost).ok_or(
            RuntimeError::ResourceAccountingUnderflow {
                resource: "global_quota_cost_units",
            },
        )?;
        if let Some(tenant) = tenant {
            let mut next_usage = ledger.tenant_usage.clone();
            next_usage
                .release_tenant_cost(tenant, cost)
                .map_err(map_budget_error)?;
            ledger.global_usage = next_global;
            ledger.tenant_usage = next_usage;
        } else {
            let next_untenanted = ledger.untenanted_usage.checked_sub(cost).ok_or(
                RuntimeError::ResourceAccountingUnderflow {
                    resource: "global_quota_cost_units",
                },
            )?;
            ledger.global_usage = next_global;
            ledger.untenanted_usage = next_untenanted;
        }
        Ok(())
    }

    pub(crate) fn set_limits(&self, tenant_limit: u64, global_limit: u64) -> RuntimeResult<()> {
        let mut ledger = self.lock();
        if ledger.global_usage > global_limit {
            return Err(RuntimeError::ResourceQuotaExceeded {
                resource: "global_quota_cost_units",
                requested: ledger.global_usage,
                available: global_limit,
            });
        }
        let max_tenant = ledger
            .tenant_usage
            .tenant_entries()
            .iter()
            .map(|(_, cost)| *cost)
            .fold(0_u64, u64::max);
        if max_tenant > tenant_limit {
            return Err(RuntimeError::ResourceQuotaExceeded {
                resource: "tenant_quota_cost_units",
                requested: max_tenant,
                available: tenant_limit,
            });
        }
        ledger.tenant_limit = tenant_limit;
        ledger.global_limit = global_limit;
        Ok(())
    }

    pub(crate) fn set_limits_unchecked(&self, tenant_limit: u64, global_limit: u64) {
        let mut ledger = self.lock();
        ledger.tenant_limit = tenant_limit;
        ledger.global_limit = global_limit;
    }

    pub(crate) fn usage(&self) -> RuntimeQuotaUsage {
        let ledger = self.lock();
        RuntimeQuotaUsage {
            tenants: ledger.tenant_usage.clone(),
            global_cost_usage: ledger.global_usage,
        }
    }

    pub(crate) fn global_usage(&self) -> u64 {
        self.lock().global_usage
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RuntimeQuotaUsage {
    tenants: ShardUsageSnapshot,
    global_cost_usage: u64,
}

impl RuntimeQuotaUsage {
    #[must_use]
    pub const fn tenants(&self) -> &ShardUsageSnapshot {
        &self.tenants
    }

    #[must_use]
    pub const fn global_cost_usage(&self) -> u64 {
        self.global_cost_usage
    }
}

use checks::{checked_global_reservation, map_budget_error, reserve_tenant_cost};

mod checks;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_with_distinguishes_cloned_and_distinct_ledgers()
    -> proptest::test_runner::TestCaseResult {
        let ledger = SharedQuotaLedger::new();
        let shared = ledger.clone();
        let independent = SharedQuotaLedger::new();
        ledger.reserve(None, 10)?;
        proptest::prop_assert!(ledger.shares_with(&shared));
        proptest::prop_assert_eq!(shared.global_usage(), 10);
        proptest::prop_assert!(!ledger.shares_with(&independent));
        proptest::prop_assert_eq!(independent.global_usage(), 0);
        Ok(())
    }

    #[test]
    fn untenant_release_cannot_drain_tenanted_global_usage() -> proptest::test_runner::TestCaseResult
    {
        let ledger = SharedQuotaLedger::new();
        let tenant = TenantId::new(7);
        ledger.reserve(Some(tenant), 10)?;

        let err = ledger.release(None, 5);
        proptest::prop_assert!(
            matches!(
                err,
                Err(RuntimeError::ResourceAccountingUnderflow {
                    resource: "global_quota_cost_units"
                })
            ),
            "assertion failed: {}",
            stringify!(matches!(
                err,
                Err(RuntimeError::ResourceAccountingUnderflow {
                    resource: "global_quota_cost_units"
                })
            ))
        );
        proptest::prop_assert_eq!(ledger.global_usage(), 10);
        proptest::prop_assert_eq!(ledger.usage().tenants().tenant_cost_usage(tenant), Ok(10));

        ledger.release(Some(tenant), 10)?;
        proptest::prop_assert_eq!(ledger.global_usage(), 0);
        proptest::prop_assert_eq!(ledger.usage().tenants().tenant_cost_usage(tenant), Ok(0));
        Ok(())
    }

    #[test]
    fn mixed_tenanted_and_untenanted_releases_stay_isolated()
    -> proptest::test_runner::TestCaseResult {
        let ledger = SharedQuotaLedger::new();
        let tenant = TenantId::new(9);
        ledger.reserve(Some(tenant), 12)?;
        ledger.reserve(None, 8)?;
        proptest::prop_assert_eq!(ledger.global_usage(), 20);

        let err = ledger.release(None, 9);
        proptest::prop_assert!(
            matches!(
                err,
                Err(RuntimeError::ResourceAccountingUnderflow {
                    resource: "global_quota_cost_units"
                })
            ),
            "assertion failed: {}",
            stringify!(matches!(
                err,
                Err(RuntimeError::ResourceAccountingUnderflow {
                    resource: "global_quota_cost_units"
                })
            ))
        );
        proptest::prop_assert_eq!(ledger.global_usage(), 20);

        ledger.release(None, 8)?;
        proptest::prop_assert_eq!(ledger.global_usage(), 12);
        ledger.release(Some(tenant), 12)?;
        proptest::prop_assert_eq!(ledger.global_usage(), 0);
        Ok(())
    }

    #[test]
    fn reserve_overflow_leaves_both_dimensions_unchanged() -> proptest::test_runner::TestCaseResult
    {
        let ledger = SharedQuotaLedger::new();
        let tenant = TenantId::new(3);
        ledger.reserve(Some(tenant), u64::MAX)?;

        let err = ledger.reserve(Some(tenant), 1);
        proptest::prop_assert!(
            matches!(
                err,
                Err(RuntimeError::ResourceQuotaExceeded {
                    resource: "global_quota_cost_units",
                    ..
                })
            ),
            "assertion failed: {}",
            stringify!(matches!(
                err,
                Err(RuntimeError::ResourceQuotaExceeded {
                    resource: "global_quota_cost_units",
                    ..
                })
            ))
        );
        proptest::prop_assert_eq!(ledger.global_usage(), u64::MAX);
        proptest::prop_assert_eq!(
            ledger.usage().tenants().tenant_cost_usage(tenant),
            Ok(u64::MAX)
        );
        Ok(())
    }
}
