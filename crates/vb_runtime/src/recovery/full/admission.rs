use vb_core::action::ActionContract;
use vb_core::ids::{ActionId, RunId, WorkflowDigest};
use vb_core::{CapabilitySet, CompiledWorkflow, RuntimePolicy};

use crate::{RuntimeError, RuntimeResult};

mod budget_cover;
mod evidence;
mod identity;
use budget_cover::{Limits, Refusal};

pub(crate) struct RecoveredAdmissionContext {
    pub(crate) run: RunId,
    pub(crate) expected_workflow: WorkflowDigest,
    pub(crate) runtime_policy: RuntimePolicy,
}

pub(crate) struct RecoveredAdmissionEvidence<'a> {
    pub(crate) context: RecoveredAdmissionContext,
    pub(crate) admission: &'a crate::admission::RunAdmission,
    pub(crate) artifact: &'a vb_storage::admission::AcceptedArtifact,
    pub(crate) workflow: &'a CompiledWorkflow,
}

pub(crate) fn action_abi_digests_from_contracts(
    contracts: &[ActionContract],
) -> RuntimeResult<Box<[(ActionId, WorkflowDigest)]>> {
    let mut digests = Vec::new();
    digests
        .try_reserve(contracts.len())
        .map_err(|_| cannot_resume_error("action_abi_digests_missing"))?;
    for contract in contracts {
        digests.push((contract.id, action_contract_abi_digest(contract)?));
    }
    Ok(digests.into_boxed_slice())
}

pub(crate) fn action_contract_abi_digest(
    contract: &ActionContract,
) -> RuntimeResult<WorkflowDigest> {
    let bytes = postcard::to_allocvec(contract)
        .map_err(|_| cannot_resume_error("action_abi_digests_missing"))?;
    Ok(WorkflowDigest::from_bytes(blake3::hash(&bytes).into()))
}

pub(crate) fn validate_recovered_admission_evidence(
    evidence: RecoveredAdmissionEvidence<'_>,
) -> RuntimeResult<()> {
    validate_current_admission(evidence.admission)?;
    let binding = crate::ipc_refinement::strict_admission_refinement(
        evidence.admission,
        evidence.artifact.digest,
        evidence.context.run,
        evidence.context.runtime_policy,
    );
    identity::validate(
        binding.run_id_matches,
        binding.policy_matches,
        binding.artifact_digest_matches,
        evidence.artifact.source_digest == evidence.context.expected_workflow,
        evidence.workflow.digest() == evidence.context.expected_workflow,
    )
    .map_err(admission_identity_error)?;
    validate_recovered_policy_digest(evidence.artifact, evidence.workflow)?;
    validate_recovered_policy_pin(evidence.admission, evidence.artifact)?;
    validate_recovered_capabilities(evidence.admission.granted_capabilities(), evidence.artifact)?;
    validate_recovered_budget(evidence.admission, evidence.workflow)
}

fn admission_identity_error(mismatch: identity::Mismatch) -> RuntimeError {
    cannot_resume_error(match mismatch {
        identity::Mismatch::Run => "admission_run_mismatch",
        identity::Mismatch::Policy => "admission_policy_mismatch",
        identity::Mismatch::Artifact => "artifact_digest_mismatch",
        identity::Mismatch::Workflow => "workflow_digest_mismatch",
    })
}

pub(crate) fn validate_current_admission(
    admission: &crate::admission::RunAdmission,
) -> RuntimeResult<()> {
    evidence::current(
        admission.budget().is_some(),
        matches!(
            admission.input_digest(),
            vb_storage::RunInputBinding::Digest(_)
        ),
        matches!(admission.policy_pin(), vb_storage::RunPolicyPin::Pinned(_)),
    )
    .map_err(|missing| {
        cannot_resume_error(match missing {
            evidence::Missing::Budget => "admission_budget_missing",
            evidence::Missing::Input => "admission_input_binding_missing",
            evidence::Missing::Policy => "admission_policy_pin_missing",
        })
    })
}

fn validate_recovered_policy_digest(
    artifact: &vb_storage::admission::AcceptedArtifact,
    workflow: &CompiledWorkflow,
) -> RuntimeResult<()> {
    let comparison = vb_storage::admission::compute_policy_digest(workflow)
        .ok()
        .map(|expected| artifact.policy_digest == expected);
    evidence::policy(comparison).map_err(|_| cannot_resume_error("admission_policy_mismatch"))
}

pub(crate) fn validate_recovered_policy_pin(
    admission: &crate::admission::RunAdmission,
    artifact: &vb_storage::admission::AcceptedArtifact,
) -> RuntimeResult<()> {
    let comparison = match admission.policy_pin() {
        vb_storage::RunPolicyPin::Unverified => None,
        vb_storage::RunPolicyPin::Pinned(pin) => Some(pin == artifact.policy_digest),
    };
    evidence::policy(comparison).map_err(|error| {
        cannot_resume_error(match error {
            evidence::PolicyError::Missing => "admission_policy_pin_missing",
            evidence::PolicyError::Mismatch => "admission_policy_pin_mismatch",
        })
    })
}

fn validate_recovered_capabilities(
    granted: &CapabilitySet,
    artifact: &vb_storage::admission::AcceptedArtifact,
) -> RuntimeResult<()> {
    let required_count = distinct_required_capability_count(&artifact.required_capabilities);
    if required_count != granted.len() {
        return Err(cannot_resume_error("admission_capabilities_mismatch"));
    }
    for required in artifact.required_capabilities.iter() {
        if !granted.grants(required) {
            return Err(cannot_resume_error("admission_capabilities_mismatch"));
        }
    }
    Ok(())
}

fn distinct_required_capability_count(required: &[vb_core::Capability]) -> usize {
    let mut count = 0usize;
    let mut remaining = required;
    while let Some((first, rest)) = remaining.split_first() {
        let duplicated_later = rest.iter().any(|candidate| {
            candidate.action_id() == first.action_id() && candidate.name() == first.name()
        });
        if !duplicated_later {
            count = count.saturating_add(1);
        }
        remaining = rest;
    }
    count
}

fn cannot_resume_error(reason: &'static str) -> RuntimeError {
    RuntimeError::RecoveryCannotResume {
        reason: String::from(reason),
    }
}

fn validate_recovered_budget(
    admission: &crate::admission::RunAdmission,
    workflow: &CompiledWorkflow,
) -> RuntimeResult<()> {
    let Some(recorded) = admission.budget() else {
        return Err(cannot_resume_error("admission_budget_missing"));
    };
    let required = vb_core::AggregateResourceBudget::from_workflow(workflow)
        .map_err(|_| cannot_resume_error("admission_budget_invalid"))?;
    let recorded = recorded
        .with_loop_tickets(workflow)
        .map_err(|_| cannot_resume_error("admission_budget_invalid"))?;
    let required = replay_requirements(&recorded, required);
    validate_recorded_budget_limits(&recorded, &required)
}

/// Before retry reservations, traces counted steps and journal bytes counted
/// one batch per step. Transitions already counted all attempts. There is no
/// format tag, so recognize only the exact historical aggregate after loop
/// normalization. Lifetime is independently checked by `budget_cover`.
/// Only change the comparison, never the admitted caps or fresh admission.
fn replay_requirements(
    recorded: &vb_core::AggregateResourceBudget,
    required: vb_core::AggregateResourceBudget,
) -> vb_core::AggregateResourceBudget {
    let attempts = u64::from(required.max_retries_per_action) + 1;
    let steps = recorded.max_trace_events;
    if steps >= required.max_trace_events
        || steps.checked_mul(attempts) != Some(required.max_transitions)
        || steps.checked_mul(u64::from(required.max_journal_batch_bytes))
            != Some(recorded.max_journal_bytes_total)
        || recorded.max_journal_bytes_total >= required.max_journal_bytes_total
    {
        return required;
    }
    let historical = vb_core::AggregateResourceBudget {
        max_trace_events: steps,
        max_journal_bytes_total: recorded.max_journal_bytes_total,
        ..required
    };
    let comparable = vb_core::AggregateResourceBudget {
        max_run_time_seconds: required.max_run_time_seconds,
        ..*recorded
    };
    if comparable == historical {
        historical
    } else {
        required
    }
}

fn validate_recorded_budget_limits(
    recorded: &vb_core::AggregateResourceBudget,
    required: &vb_core::AggregateResourceBudget,
) -> RuntimeResult<()> {
    budget_cover::judge(&limits(recorded), &limits(required)).map_err(|refusal| {
        cannot_resume_error(match refusal {
            Refusal::RunTime => "admission_budget_lifetime_invalid",
            Refusal::Insufficient => "admission_budget_insufficient",
        })
    })
}

/// Names every field once, so that a new one does not compile until it counts.
fn limits(budget: &vb_core::AggregateResourceBudget) -> Limits {
    macro_rules! all_of {
        ($($counted:ident)*) => {{
            let vb_core::AggregateResourceBudget { max_run_time_seconds, $($counted),* } = *budget;
            Limits { run_time: max_run_time_seconds, counted: [$(u64::from($counted)),*] }
        }};
    }
    all_of! {
        max_steps_executable max_action_tickets max_parallel_in_flight max_retries_per_action
        max_gather_pages max_gather_items max_for_each_iterations max_together_branches
        max_repeat_attempts max_result_bytes max_total_slots_written max_timer_entries
        max_trace_events max_queue_depth max_journal_batch_bytes max_ipc_payload_bytes
        max_blob_bytes max_input_bytes max_step_budget_per_tick max_transitions_per_tick
        max_open_gates max_signal_subscriptions max_incident_emissions max_transitions
        max_journal_bytes_total max_value_store_entries max_cost_units
    }
}

#[cfg(test)]
#[path = "admission_tests.rs"]
mod admission_tests;
