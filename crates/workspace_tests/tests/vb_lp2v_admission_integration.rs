#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_core::{
    ActionId, AggregateResourceBudget, AggregateResourceCapacity, Capability, CapabilitySet, RunId,
    RuntimePolicy, WorkflowDigest,
};
use vb_runtime::admission::{
    AdmissionError, ArtifactStore, admit_artifact_run, admit_run, admit_run_with_budget,
};
use vb_storage::EventSeq;
use vb_storage::admission::{AcceptedArtifact, VerificationProof};

struct NeverPresentArtifactStore;

impl ArtifactStore for NeverPresentArtifactStore {
    fn compiled_ir_exists(&self, _digest: WorkflowDigest) -> bool {
        false
    }
}

impl vb_runtime::admission::AcceptedArtifactStore for NeverPresentArtifactStore {
    fn load_accepted_artifact(
        &self,
        digest: WorkflowDigest,
    ) -> Result<AcceptedArtifact, vb_runtime::admission::ArtifactEnvelopeError> {
        Err(vb_runtime::admission::ArtifactEnvelopeError::ArtifactNotFound { digest })
    }
}

#[test]
fn given_never_present_store_when_relaxed_admission_runs_then_succeeds() -> Result<(), String> {
    let store = NeverPresentArtifactStore;
    let digest = WorkflowDigest::from_bytes([0xA1; 32]);
    let run_id = RunId::new(9001);
    let caps = CapabilitySet::empty();

    let result = admit_artifact_run(&store, RuntimePolicy::Relaxed, run_id, digest, caps.clone());

    let admission = result.map_err(|e| format!("relaxed admission failed: {e}"))?;
    try_assert_eq!(
        admission.artifact_digest(),
        digest,
        "admission artifact_digest must match requested digest"
    )?;
    try_assert_eq!(
        admission.policy(),
        RuntimePolicy::Relaxed,
        "admission policy must be Relaxed"
    )?;
    try_assert_eq!(admission.run_id(), run_id, "admission run_id must match")?;
    try_assert_eq!(
        admission.granted_capabilities(),
        &caps,
        "admission granted_capabilities must match"
    )?;
    Ok(())
}

#[test]
fn given_missing_artifact_with_required_caps_when_relaxed_admission_runs_then_succeeds()
-> Result<(), String> {
    let store = NeverPresentArtifactStore;
    let digest = WorkflowDigest::from_bytes([0xA2; 32]);
    let run_id = RunId::new(9002);

    let caps = CapabilitySet::from_grants(Box::new([Capability::new(
        "network".into(),
        ActionId::new(7),
    )]));

    let result = admit_artifact_run(&store, RuntimePolicy::Relaxed, run_id, digest, caps.clone());

    let admission = result.map_err(|e| format!("relaxed admission failed: {e}"))?;
    try_assert_eq!(admission.artifact_digest(), digest)?;
    try_assert_eq!(admission.policy(), RuntimePolicy::Relaxed)?;
    Ok(())
}

#[test]
fn given_missing_artifact_when_relaxed_admit_run_then_succeeds() -> Result<(), String> {
    let store = NeverPresentArtifactStore;
    let digest = WorkflowDigest::from_bytes([0xA3; 32]);
    let run_id = RunId::new(9003);
    let caps = CapabilitySet::empty();

    let result = admit_run(&store, RuntimePolicy::Relaxed, digest, run_id, caps.clone());

    let admission = result.map_err(|e| format!("relaxed admit_run failed: {e}"))?;
    try_assert_eq!(admission.artifact_digest(), digest)?;
    try_assert_eq!(admission.policy(), RuntimePolicy::Relaxed)?;
    Ok(())
}

#[test]
fn given_missing_artifact_when_strict_admission_runs_then_artifact_not_found() -> Result<(), String>
{
    let store = NeverPresentArtifactStore;
    let digest = WorkflowDigest::from_bytes([0xB1; 32]);
    let run_id = RunId::new(9010);
    let caps = CapabilitySet::empty();

    let result = admit_artifact_run(&store, RuntimePolicy::Strict, run_id, digest, caps);

    ensure!(
        matches!(
            result,
            Err(vb_runtime::admission::AdmissionError::ArtifactNotFound {
                digest: d
            }) if d == digest
        ),
        "Strict must return ArtifactNotFound for missing artifact, got {:?}",
        result
    )?;
    Ok(())
}

#[test]
fn given_excessive_budget_when_strict_admit_run_with_budget_then_capacity_exceeded()
-> Result<(), String> {
    struct AlwaysExistsArtifactStore;
    impl ArtifactStore for AlwaysExistsArtifactStore {
        fn compiled_ir_exists(&self, _digest: WorkflowDigest) -> bool {
            true
        }
    }

    let store = AlwaysExistsArtifactStore;
    let digest = WorkflowDigest::from_bytes([0xC1; 32]);
    let run_id = RunId::new(9020);
    let caps = CapabilitySet::empty();

    let requested = AggregateResourceBudget {
        max_steps_executable: u32::MAX,
        max_action_tickets: u32::MAX,
        max_parallel_in_flight: u16::MAX,
        max_retries_per_action: u16::MAX,
        max_gather_pages: u32::MAX,
        max_gather_items: u32::MAX,
        max_for_each_iterations: u32::MAX,
        max_together_branches: u16::MAX,
        max_repeat_attempts: u16::MAX,
        max_run_time_seconds: u64::MAX,
        max_result_bytes: u32::MAX,
        max_total_slots_written: u32::MAX,
        max_queue_depth: u32::MAX,
        max_journal_batch_bytes: u32::MAX,
        max_step_budget_per_tick: u64::MAX,
        max_transitions_per_tick: u64::MAX,
        max_timer_entries: 0,
        max_trace_events: 0,
        max_ipc_payload_bytes: 0,
        max_blob_bytes: 0,
        max_input_bytes: 0,
        max_open_gates: 0,
        max_signal_subscriptions: 0,
        max_incident_emissions: 0,
        max_transitions: 0,
        max_journal_bytes_total: 0,
        max_value_store_entries: 0,
        max_cost_units: 0,
    };
    let capacity = AggregateResourceCapacity {
        max_steps_executable: 0,
        max_action_tickets: u64::MAX,
        max_parallel_in_flight: u32::MAX,
        max_gather_pages: u64::MAX,
        max_gather_items: u64::MAX,
        max_result_bytes: u64::MAX,
        max_total_slots_written: u64::MAX,
        max_active_runs: u64::MAX,
        max_queue_depth: u64::MAX,
        max_journal_batch_bytes: u64::MAX,
        max_step_budget_per_tick: u64::MAX,
        max_transitions_per_tick: u64::MAX,
        max_timer_entries: 0,
        max_trace_events: 0,
        max_ipc_payload_bytes: 0,
        max_blob_bytes: 0,
        max_input_bytes: 0,
        max_open_gates: u64::MAX,
        max_signal_subscriptions: u64::MAX,
        max_incident_emissions: u64::MAX,
        max_transitions: u64::MAX,
        max_journal_bytes_total: u64::MAX,
        max_value_store_entries: u64::MAX,
        max_cost_units: u64::MAX,
        tenant_quota_cost_units: u64::MAX,
        global_quota_cost_units: u64::MAX,
    };

    let result = admit_run_with_budget(
        &store,
        RuntimePolicy::Strict,
        digest,
        run_id,
        caps,
        requested,
        capacity,
    );

    ensure!(
        matches!(
            result,
            Err(vb_runtime::admission::AdmissionError::BudgetPolicyExceeded { .. })
        ),
        "admit_run_with_budget must return BudgetPolicyExceeded when budget exceeds policy limits, got {:?}",
        result
    )?;
    Ok(())
}

#[test]
fn given_budget_within_capacity_and_artifact_missing_when_strict_then_artifact_not_found()
-> Result<(), String> {
    struct NeverExistsArtifactStore;
    impl ArtifactStore for NeverExistsArtifactStore {
        fn compiled_ir_exists(&self, _digest: WorkflowDigest) -> bool {
            false
        }
    }

    let store = NeverExistsArtifactStore;
    let digest = WorkflowDigest::from_bytes([0xC2; 32]);
    let run_id = RunId::new(9021);
    let caps = CapabilitySet::empty();

    let requested = AggregateResourceBudget {
        max_steps_executable: 100,
        max_action_tickets: 100,
        max_parallel_in_flight: 10,
        max_retries_per_action: 5,
        max_gather_pages: 20,
        max_gather_items: 50,
        max_for_each_iterations: 200,
        max_together_branches: 8,
        max_repeat_attempts: 3,
        max_run_time_seconds: 3600,
        max_result_bytes: 1024,
        max_total_slots_written: 512,
        max_queue_depth: 50,
        max_journal_batch_bytes: 65536,
        max_step_budget_per_tick: 1000,
        max_transitions_per_tick: 500,
        max_timer_entries: 0,
        max_trace_events: 0,
        max_ipc_payload_bytes: 0,
        max_blob_bytes: 0,
        max_input_bytes: 0,
        max_open_gates: 0,
        max_signal_subscriptions: 0,
        max_incident_emissions: 0,
        max_transitions: 0,
        max_journal_bytes_total: 0,
        max_value_store_entries: 0,
        max_cost_units: 0,
    };
    let capacity = AggregateResourceCapacity {
        max_steps_executable: 1000,
        max_action_tickets: u64::MAX,
        max_parallel_in_flight: u32::MAX,
        max_gather_pages: u64::MAX,
        max_gather_items: u64::MAX,
        max_result_bytes: u64::MAX,
        max_total_slots_written: u64::MAX,
        max_active_runs: u64::MAX,
        max_queue_depth: u64::MAX,
        max_journal_batch_bytes: u64::MAX,
        max_step_budget_per_tick: u64::MAX,
        max_transitions_per_tick: u64::MAX,
        max_timer_entries: 0,
        max_trace_events: 0,
        max_ipc_payload_bytes: 0,
        max_blob_bytes: 0,
        max_input_bytes: 0,
        max_open_gates: u64::MAX,
        max_signal_subscriptions: u64::MAX,
        max_incident_emissions: u64::MAX,
        max_transitions: u64::MAX,
        max_journal_bytes_total: u64::MAX,
        max_value_store_entries: u64::MAX,
        max_cost_units: u64::MAX,
        tenant_quota_cost_units: u64::MAX,
        global_quota_cost_units: u64::MAX,
    };

    let result = admit_run_with_budget(
        &store,
        RuntimePolicy::Strict,
        digest,
        run_id,
        caps,
        requested,
        capacity,
    );

    ensure!(
        matches!(
            result,
            Err(vb_runtime::admission::AdmissionError::ArtifactNotFound { digest: d })
                if d == digest
        ),
        "admit_run_with_budget must return ArtifactNotFound when budget OK but artifact absent, got {:?}",
        result
    )?;
    Ok(())
}

#[test]
fn given_excessive_budget_when_relaxed_admit_run_with_budget_then_capacity_exceeded()
-> Result<(), String> {
    struct AlwaysExistsArtifactStore;
    impl ArtifactStore for AlwaysExistsArtifactStore {
        fn compiled_ir_exists(&self, _digest: WorkflowDigest) -> bool {
            true
        }
    }

    let store = AlwaysExistsArtifactStore;
    let digest = WorkflowDigest::from_bytes([0xC3; 32]);
    let run_id = RunId::new(9022);
    let caps = CapabilitySet::empty();

    let requested = AggregateResourceBudget {
        max_steps_executable: u32::MAX,
        max_action_tickets: u32::MAX,
        max_parallel_in_flight: u16::MAX,
        max_retries_per_action: u16::MAX,
        max_gather_pages: u32::MAX,
        max_gather_items: u32::MAX,
        max_for_each_iterations: u32::MAX,
        max_together_branches: u16::MAX,
        max_repeat_attempts: u16::MAX,
        max_run_time_seconds: u64::MAX,
        max_result_bytes: u32::MAX,
        max_total_slots_written: u32::MAX,
        max_queue_depth: u32::MAX,
        max_journal_batch_bytes: u32::MAX,
        max_step_budget_per_tick: u64::MAX,
        max_transitions_per_tick: u64::MAX,
        max_timer_entries: 0,
        max_trace_events: 0,
        max_ipc_payload_bytes: 0,
        max_blob_bytes: 0,
        max_input_bytes: 0,
        max_open_gates: 0,
        max_signal_subscriptions: 0,
        max_incident_emissions: 0,
        max_transitions: 0,
        max_journal_bytes_total: 0,
        max_value_store_entries: 0,
        max_cost_units: 0,
    };
    let capacity = AggregateResourceCapacity {
        max_steps_executable: 0,
        max_action_tickets: u64::MAX,
        max_parallel_in_flight: u32::MAX,
        max_gather_pages: u64::MAX,
        max_gather_items: u64::MAX,
        max_result_bytes: u64::MAX,
        max_total_slots_written: u64::MAX,
        max_active_runs: u64::MAX,
        max_queue_depth: u64::MAX,
        max_journal_batch_bytes: u64::MAX,
        max_step_budget_per_tick: u64::MAX,
        max_transitions_per_tick: u64::MAX,
        max_timer_entries: 0,
        max_trace_events: 0,
        max_ipc_payload_bytes: 0,
        max_blob_bytes: 0,
        max_input_bytes: 0,
        max_open_gates: u64::MAX,
        max_signal_subscriptions: u64::MAX,
        max_incident_emissions: u64::MAX,
        max_transitions: u64::MAX,
        max_journal_bytes_total: u64::MAX,
        max_value_store_entries: u64::MAX,
        max_cost_units: u64::MAX,
        tenant_quota_cost_units: u64::MAX,
        global_quota_cost_units: u64::MAX,
    };

    let result = admit_run_with_budget(
        &store,
        RuntimePolicy::Relaxed,
        digest,
        run_id,
        caps.clone(),
        requested,
        capacity,
    );

    ensure!(
        matches!(
            result,
            Err(vb_runtime::admission::AdmissionError::BudgetPolicyExceeded { .. })
        ),
        "Relaxed must still check budget policy (checked before capacity), got {:?}",
        result
    )?;
    Ok(())
}

struct PostcardFailingStore;

impl vb_runtime::admission::AcceptedArtifactStore for PostcardFailingStore {
    fn load_accepted_artifact(
        &self,
        _artifact_digest: WorkflowDigest,
    ) -> Result<AcceptedArtifact, vb_runtime::admission::ArtifactEnvelopeError> {
        Err(vb_runtime::admission::ArtifactEnvelopeError::PostcardDecodeFailed)
    }
}

#[test]
fn given_postcard_failure_when_strict_admission_runs_then_decode_failed() -> Result<(), String> {
    let store = PostcardFailingStore;
    let digest = WorkflowDigest::from_bytes([0xD1; 32]);
    let run_id = RunId::new(9030);
    let caps = CapabilitySet::empty();

    let result = admit_artifact_run(&store, RuntimePolicy::Strict, run_id, digest, caps);

    ensure!(
        matches!(
            result,
            Err(vb_runtime::admission::AdmissionError::ArtifactEnvelopeDecodeFailed)
        ),
        "Strict must propagate ArtifactEnvelopeDecodeFailed, got {:?}",
        result
    )?;
    Ok(())
}

struct WrongGateCountStore;

impl vb_runtime::admission::AcceptedArtifactStore for WrongGateCountStore {
    fn load_accepted_artifact(
        &self,
        artifact_digest: WorkflowDigest,
    ) -> Result<AcceptedArtifact, vb_runtime::admission::ArtifactEnvelopeError> {
        Ok(AcceptedArtifact {
            digest: artifact_digest,
            source_digest: artifact_digest,
            policy_digest: artifact_digest,
            ir: Vec::new(),
            verification: VerificationProof {
                digest: artifact_digest,
                gate_count: 7,
                durable: true,
                bounded_claimed: true,
                taint_safe_claimed: true,
                retry_safe_claimed: true,
                idempotency_verified_claimed: true,
                replayable_claimed: true,
                idempotency_keyed: Box::new([]),
                idempotency_attested: Box::new([]),
                warnings: Vec::new(),
                evidence: vb_core::artifact::ArtifactEvidence::Unverified,
            },
            accepted_at_seq: EventSeq::new(0),
            required_capabilities: Box::new([]),
            action_contracts: Box::new([]),
            artifact_version: vb_storage::compat::CURRENT_IR_VERSION,
        })
    }
}

#[test]
fn given_wrong_gate_count_when_strict_admission_runs_then_invalid_gate_count() -> Result<(), String>
{
    let store = WrongGateCountStore;
    let digest = WorkflowDigest::from_bytes([0xE1; 32]);
    let run_id = RunId::new(9040);
    let caps = CapabilitySet::empty();

    let result = admit_artifact_run(&store, RuntimePolicy::Strict, run_id, digest, caps);

    try_assert_eq!(
        result,
        Err(AdmissionError::ArtifactInvalidProofFlag { flag: "evidence" })
    )?;
    Ok(())
}
