#![forbid(unsafe_code)]

use std::sync::Arc;
use thiserror::Error;
use vb_core::budget::{
    AggregateBudgetError, AggregateResourceBudget, AggregateResourceCapacity,
    AggregateResourceUsage, BoundednessPolicy, ShardUsageSnapshot, check_global_quota,
    check_tenant_quota, validate_aggregate_budget,
};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{ActionId, RunId, TenantId, WorkflowDigest};
use vb_core::policy::RuntimePolicy;
use vb_storage::EventSeq;
use vb_storage::RunInputBinding;
use vb_storage::RunPolicyPin;
use vb_storage::compat::CompatDecision;

mod decision;

pub fn admit_run_with_budget(
    store: &dyn ArtifactStore,
    policy: RuntimePolicy,
    digest: WorkflowDigest,
    run_id: RunId,
    caps: CapabilitySet,
    requested: AggregateResourceBudget,
    available: AggregateResourceCapacity,
) -> Result<RunAdmission, AdmissionError> {
    admit_run_with_budget_policy(
        store,
        policy,
        digest,
        run_id,
        caps,
        AdmissionBudgetRequest {
            requested,
            available,
            policy: BoundednessPolicy::DEFAULT,
        },
    )
}

pub fn admit_run_with_budget_policy(
    store: &dyn ArtifactStore,
    policy: RuntimePolicy,
    digest: WorkflowDigest,
    run_id: RunId,
    caps: CapabilitySet,
    budget: AdmissionBudgetRequest,
) -> Result<RunAdmission, AdmissionError> {
    validate_requested_budget(&budget)?;
    match policy {
        RuntimePolicy::Strict | RuntimePolicy::Journaled if !store.compiled_ir_exists(digest) => {
            return Err(AdmissionError::ArtifactNotFound { digest });
        }
        RuntimePolicy::Strict | RuntimePolicy::Journaled | RuntimePolicy::Relaxed => {}
        _ => {
            return Err(AdmissionError::ArtifactInvalidProofFlag {
                flag: "runtime_policy",
            });
        }
    }
    Ok(RunAdmission::with_budget(
        digest,
        run_id,
        caps,
        policy,
        budget.requested,
    ))
}

#[allow(clippy::too_many_arguments)]
pub fn admit_run_with_budget_and_tenant_quota(
    store: &dyn ArtifactStore,
    policy: RuntimePolicy,
    digest: WorkflowDigest,
    run_id: RunId,
    caps: CapabilitySet,
    budget: AdmissionBudgetRequest,
    tenant_cost_usage: u64,
    tenant_quota: u64,
) -> Result<RunAdmission, AdmissionError> {
    check_tenant_quota(
        tenant_cost_usage,
        budget.requested.max_cost_units,
        tenant_quota,
    )
    .map_err(map_budget_error)?;
    admit_run_with_budget_policy(store, policy, digest, run_id, caps, budget)
}

#[allow(clippy::too_many_arguments)]
pub fn admit_run_with_budget_and_tenant_quota_from_snapshot(
    store: &dyn ArtifactStore,
    policy: RuntimePolicy,
    digest: WorkflowDigest,
    run_id: RunId,
    caps: CapabilitySet,
    budget: AdmissionBudgetRequest,
    tenant: TenantId,
    usage: &ShardUsageSnapshot,
    tenant_quota: u64,
) -> Result<RunAdmission, AdmissionError> {
    let tenant_cost_usage = usage.tenant_cost_usage(tenant).map_err(map_budget_error)?;
    check_tenant_quota(
        tenant_cost_usage,
        budget.requested.max_cost_units,
        tenant_quota,
    )
    .map_err(map_budget_error)?;
    let admission = admit_run_with_budget_policy(store, policy, digest, run_id, caps, budget)?;
    Ok(admission.with_tenant(tenant))
}

#[allow(clippy::too_many_arguments)]
pub fn admit_run_with_budget_and_global_quota(
    store: &dyn ArtifactStore,
    policy: RuntimePolicy,
    digest: WorkflowDigest,
    run_id: RunId,
    caps: CapabilitySet,
    budget: AdmissionBudgetRequest,
    global_cost_usage: u64,
    global_quota: u64,
) -> Result<RunAdmission, AdmissionError> {
    check_global_quota(
        global_cost_usage,
        budget.requested.max_cost_units,
        global_quota,
    )
    .map_err(map_budget_error)?;
    admit_run_with_budget_policy(store, policy, digest, run_id, caps, budget)
}

fn validate_requested_budget(budget: &AdmissionBudgetRequest) -> Result<(), AdmissionError> {
    if budget.requested.max_run_time_seconds == 0 {
        return Err(AdmissionError::ResourceBudgetInvalidCapacity {
            resource: "max_run_time_seconds",
        });
    }
    validate_aggregate_budget(&budget.requested, &budget.policy).map_err(map_budget_error)?;
    let requested_usage = AggregateResourceUsage::default()
        .try_add_budget(&budget.requested)
        .map_err(map_budget_error)?;
    requested_usage
        .check_policy(&budget.policy)
        .map_err(map_budget_error)?;
    requested_usage
        .fits_within(&budget.available)
        .map_err(map_budget_error)
}

pub fn check_capability(
    action: ActionId,
    required: &Capability,
    granted: &CapabilitySet,
) -> Result<(), AdmissionError> {
    if granted.grants(required) {
        Ok(())
    } else {
        Err(AdmissionError::CapabilityDenied {
            action,
            required: required.clone(),
            granted: granted.clone(),
        })
    }
}

include!("admission/parts/chunk_001_types_errors_traits.rs");
include!("admission/parts/chunk_002_records.rs");
include!("admission/parts/chunk_003_stores.rs");
include!("admission/parts/chunk_004_validation.rs");
include!("admission/parts/chunk_005_admit_core.rs");
include!("admission/parts/chunk_006_admit_budget.rs");

#[cfg(kani)]
#[path = "verification/kani/rejected_envelope.rs"]
mod rejected_envelope;
#[cfg(kani)]
pub(crate) use rejected_envelope::admit_rejected_envelope;

#[cfg(test)]
#[path = "admission/tests.rs"]
mod tests;

#[cfg(test)]
mod artifact_envelope_tests {
    include!("admission/artifact_envelope_tests.rs");
}

#[path = "admission/registered_verification.rs"]
mod registered_verification;
#[cfg(kani)]
pub(crate) use registered_verification::require_registered_evidence;
pub(crate) use registered_verification::{verify_stored_artifact, verify_stored_artifact_detailed};
