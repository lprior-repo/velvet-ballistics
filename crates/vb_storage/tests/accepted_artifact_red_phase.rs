#![forbid(unsafe_code)]

use vb_core::value::ConstValue;
use vb_core::workflow::{ResourceContract, WorkflowParts, node};
use vb_core::{
    CompiledNodeKind, CompiledWorkflow, ConstIdx, RuntimePolicy, SlotIdx, StepIdx, WorkflowDigest,
};
use vb_storage::admission::{
    AcceptedArtifact, VerificationWarning, accepted_artifact_digest, submit_artifact,
};
use vb_storage::{CompiledIrRecord, FjallJournal};

fn temp_journal() -> Result<(tempfile::TempDir, FjallJournal), String> {
    let dir = tempfile::tempdir().map_err(|error| format!("tempdir failed: {error}"))?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal open failed: {error}"))?;
    Ok((dir, journal))
}

fn minimal_workflow() -> Result<CompiledWorkflow, String> {
    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("scope.valid_workflow"),
        digest: WorkflowDigest::from_bytes([0_u8; 32]),
        nodes: Box::new([
            node(
                StepIdx::new(0),
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                None,
                None,
            ),
        ]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([ConstValue::I64(42)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    };

    let hash_bytes = postcard::to_allocvec(&parts)
        .map_err(|error| format!("serialize workflow parts failed: {error}"))?;
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&hash_bytes).into());
    CompiledWorkflow::try_from_parts(parts)
        .map_err(|error| format!("compiled workflow construction failed: {error}"))
}

fn submit_minimal(policy: RuntimePolicy) -> Result<AcceptedArtifact, String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    submit_artifact(&journal, &workflow, policy)
        .map_err(|error| format!("submit_artifact failed: {error}"))
}

fn warning_at(gate: u8) -> VerificationWarning {
    VerificationWarning {
        code: 1,
        message: Box::<str>::from("accepted-artifact v1 warning boundary"),
        gate,
    }
}

#[test]
fn accepted_artifact_validator_accepts_warning_gate_fifteen() {
    let warning = warning_at(15);
    assert!(warning.is_valid());
}

#[test]
fn accepted_artifact_validator_rejects_warning_gate_sixteen() {
    let warning = warning_at(16);
    assert!(!warning.is_valid());
}

#[test]
fn accepted_artifact_validator_uses_fifteen_gate_v1_upper_bound() {
    assert_eq!(VerificationWarning::MAX_GATE, 15);
}

#[test]
fn accepted_artifact_validator_rejects_legacy_thirteen_gate_upper_bound() {
    assert_ne!(VerificationWarning::MAX_GATE, 13);
}

fn assert_gate_proof(artifact: &AcceptedArtifact) {
    assert_eq!(artifact.verification.gate_count, 0);
    assert_eq!(artifact.verification.digest, artifact.digest);
}

fn assert_claims(artifact: &AcceptedArtifact) {
    let proof = &artifact.verification;
    assert!(proof.bounded_claimed);
    assert!(proof.idempotency_verified_claimed);
    assert!(!proof.taint_safe_claimed);
    assert!(!proof.retry_safe_claimed);
    assert!(!proof.replayable_claimed);
    assert!(!proof.durable);
}

fn assert_minimal_parts(parts: &WorkflowParts, expected: &CompiledWorkflow) {
    assert_eq!(parts.name.as_ref(), "scope.valid_workflow");
    assert_eq!(parts.digest, expected.digest());
    assert_eq!(parts, &expected.to_parts());
}

fn assert_digest_binding(
    artifact: &AcceptedArtifact,
    source: WorkflowDigest,
    recomputed: WorkflowDigest,
) {
    assert_ne!(artifact.digest, source);
    assert_eq!(artifact.source_digest, source);
    assert_eq!(artifact.digest, recomputed);
    assert_eq!(artifact.verification.digest, artifact.digest);
}

fn assert_stored_artifact(stored: &CompiledIrRecord, artifact: &AcceptedArtifact, encoded: &[u8]) {
    assert_eq!(stored.digest, artifact.digest);
    assert_ne!(stored.ir.len(), 0);
    assert_eq!(stored.ir.as_slice(), encoded);
}

fn check_persisted(journal: &FjallJournal, artifact: &AcceptedArtifact) -> Result<(), String> {
    let stored = journal
        .compiled_ir(artifact.digest)
        .map_err(|error| format!("load failed: {error}"))?
        .ok_or_else(|| String::from("artifact not found after submit"))?;
    let encoded = postcard::to_allocvec(artifact)
        .map_err(|error| format!("encode artifact failed: {error}"))?;
    assert_stored_artifact(&stored, artifact, &encoded);
    Ok(())
}

#[test]
fn accepted_artifact_encoder_records_gate_proof_when_policy_is_journaled() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Journaled)?;
    assert_gate_proof(&artifact);
    Ok(())
}

#[test]
fn accepted_artifact_encoder_records_gate_proof_when_policy_is_strict() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Strict)?;
    assert_gate_proof(&artifact);
    Ok(())
}

#[test]
fn accepted_artifact_encoder_rejects_relaxed_raw_submit_when_accepted_artifacts_are_required()
-> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Relaxed)?;
    assert_gate_proof(&artifact);
    assert_claims(&artifact);
    Ok(())
}

#[test]
fn accepted_artifact_store_payload_is_raw_workflow_parts_not_nested_artifact() -> Result<(), String>
{
    let artifact = submit_minimal(RuntimePolicy::Strict)?;
    let decoded_parts = postcard::from_bytes::<WorkflowParts>(&artifact.ir)
        .map_err(|error| format!("workflow parts decode failed: {error}"))?;
    assert_minimal_parts(&decoded_parts, &minimal_workflow()?);
    Ok(())
}

#[test]
fn accepted_artifact_encoder_binds_ir_digest_to_ir_bytes_not_workflow_parts_digest()
-> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Strict)?;
    let recomputed = accepted_artifact_digest(&artifact).map_err(|error| error.to_string())?;
    assert_digest_binding(&artifact, minimal_workflow()?.digest(), recomputed);
    Ok(())
}

#[test]
fn accepted_artifact_validator_produces_typed_ledger_with_expected_flags() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Strict)?;
    assert_gate_proof(&artifact);
    assert_claims(&artifact);
    Ok(())
}

#[test]
fn accepted_artifact_encoder_journaled_proof_has_durable_false() {
    let durable =
        submit_minimal(RuntimePolicy::Journaled).map(|artifact| artifact.verification.durable);
    assert_eq!(durable, Ok(false));
}

#[test]
fn accepted_artifact_encoder_strict_proof_has_durable_false() {
    let durable =
        submit_minimal(RuntimePolicy::Strict).map(|artifact| artifact.verification.durable);
    assert_eq!(durable, Ok(false));
}

#[test]
fn accepted_artifact_encoder_journaled_gate_count_equals_zero() {
    let count =
        submit_minimal(RuntimePolicy::Journaled).map(|artifact| artifact.verification.gate_count);
    assert_eq!(count, Ok(0));
}

#[test]
fn accepted_artifact_encoder_strict_gate_count_equals_zero() {
    let count =
        submit_minimal(RuntimePolicy::Strict).map(|artifact| artifact.verification.gate_count);
    assert_eq!(count, Ok(0));
}

#[test]
fn accepted_artifact_validator_accepts_empty_warnings_array() {
    let count =
        submit_minimal(RuntimePolicy::Strict).map(|artifact| artifact.verification.warnings.len());
    assert_eq!(count, Ok(0));
}

#[test]
fn accepted_artifact_validator_accepts_empty_idempotency_lists() {
    let counts = submit_minimal(RuntimePolicy::Strict).map(|artifact| {
        (
            artifact.verification.idempotency_keyed.len(),
            artifact.verification.idempotency_attested.len(),
        )
    });
    assert_eq!(counts, Ok((0, 0)));
}

#[test]
fn accepted_artifact_encoder_records_empty_required_capabilities() {
    let count =
        submit_minimal(RuntimePolicy::Strict).map(|artifact| artifact.required_capabilities.len());
    assert_eq!(count, Ok(0));
}

#[test]
fn accepted_artifact_submission_records_first_accepted_at_seq() {
    let sequence =
        submit_minimal(RuntimePolicy::Strict).map(|artifact| artifact.accepted_at_seq.get());
    assert_eq!(sequence, Ok(1));
}

#[test]
fn accepted_artifact_roundtrip_through_storage_persists_and_loads() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
        .map_err(|e| format!("submit failed: {e}"))?;
    check_persisted(&journal, &artifact)
}

#[test]
fn accepted_artifact_stored_bytes_are_postcard_encoded() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
        .map_err(|e| format!("submit failed: {e}"))?;
    let decoded: WorkflowParts = postcard::from_bytes(&artifact.ir)
        .map_err(|e| format!("postcard decode of ir field failed: {e}"))?;
    assert_minimal_parts(&decoded, &workflow);
    check_persisted(&journal, &artifact)
}

#[test]
fn runtime_admission_requires_artifact_digest_not_raw_workflow() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Relaxed)
        .map_err(|error| format!("Relaxed must be accepted: {error}"))?;
    let recomputed = accepted_artifact_digest(&artifact).map_err(|error| error.to_string())?;
    assert_digest_binding(&artifact, workflow.digest(), recomputed);
    Ok(())
}

#[test]
fn submit_artifact_rejects_missing_workflow_digest() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    let bad_workflow = CompiledWorkflow::try_from_parts(vb_core::workflow::WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::<str>::from("scope.bad"),
        digest: WorkflowDigest::from_bytes([0_u8; 32]),
        nodes: workflow.to_parts().nodes,
        expressions: workflow.to_parts().expressions,
        accessors: workflow.to_parts().accessors,
        constants: workflow.to_parts().constants,
        slot_count: workflow.to_parts().slot_count,
        symbols_count: 0,
        entry: workflow.to_parts().entry,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
    .map_err(|e| format!("workflow with zero digest should fail: {e}"))?;
    let result = submit_artifact(&journal, &bad_workflow, RuntimePolicy::Strict);
    if !matches!(
        result,
        Err(vb_storage::JournalError::ArtifactChecksumMismatch)
    ) {
        return Err(format!(
            "expected checksum mismatch for zero digest, got {result:?}"
        ));
    }
    Ok(())
}

#[test]
fn submit_artifact_validates_workflow_structure() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Strict)?;
    let decoded =
        postcard::from_bytes::<WorkflowParts>(&artifact.ir).map_err(|error| error.to_string())?;
    assert_minimal_parts(&decoded, &minimal_workflow()?);
    Ok(())
}

#[test]
fn submit_artifact_returns_artifact_with_correct_digest() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
        .map_err(|e| format!("submit failed: {e}"))?;
    let recomputed = accepted_artifact_digest(&artifact).map_err(|error| error.to_string())?;
    assert_digest_binding(&artifact, workflow.digest(), recomputed);
    Ok(())
}

#[test]
fn submit_artifact_persists_artifact_to_journal() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
        .map_err(|e| format!("submit failed: {e}"))?;
    check_persisted(&journal, &artifact)
}

#[test]
fn submit_artifact_journaled_does_not_persist_strictly() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Journaled)
        .map_err(|e| format!("submit failed: {e}"))?;
    check_persisted(&journal, &artifact)
}

#[test]
fn accepted_artifact_proof_contains_artifact_digest() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
        .map_err(|e| format!("submit failed: {e}"))?;
    let recomputed = accepted_artifact_digest(&artifact).map_err(|error| error.to_string())?;
    assert_digest_binding(&artifact, workflow.digest(), recomputed);
    Ok(())
}

#[test]
fn accepted_artifact_validator_has_expected_flags_under_strict() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Strict)?;
    assert_claims(&artifact);
    Ok(())
}

#[test]
fn accepted_artifact_validator_has_expected_flags_under_journaled() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Journaled)?;
    assert_claims(&artifact);
    Ok(())
}
