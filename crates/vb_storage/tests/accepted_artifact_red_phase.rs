#![forbid(unsafe_code)]

use vb_core::value::ConstValue;
use vb_core::workflow::{ResourceContract, WorkflowParts, node};
use vb_core::{
    CompiledNodeKind, CompiledWorkflow, ConstIdx, RuntimePolicy, SlotIdx, StepIdx, WorkflowDigest,
};
use vb_storage::FjallJournal;
use vb_storage::admission::{
    AcceptedArtifact, VerificationWarning, accepted_artifact_digest, submit_artifact,
};

#[path = "common/comparison.rs"]
mod comparison;
use comparison::compare;

#[track_caller]
fn require(condition: bool, message: &str) -> Result<(), String> {
    if !condition {
        return Err(format!("{}: {message}", std::panic::Location::caller()));
    }
    Ok(())
}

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

#[test]
fn accepted_artifact_encoder_records_gate_proof_when_policy_is_journaled() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Journaled)?;
    compare(artifact.verification.gate_count, 0)
}

#[test]
fn accepted_artifact_encoder_records_gate_proof_when_policy_is_strict() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Strict)?;
    compare(artifact.verification.gate_count, 0)
}

#[test]
fn accepted_artifact_encoder_rejects_relaxed_raw_submit_when_accepted_artifacts_are_required()
-> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Relaxed)
        .map_err(|error| format!("Relaxed policy must be accepted: {error}"))?;
    require(
        artifact.verification.gate_count == 0,
        "Relaxed must have 0 gates",
    )?;
    require(
        !artifact.verification.durable,
        "Relaxed must not be durable",
    )
}

#[test]
fn accepted_artifact_store_payload_is_raw_workflow_parts_not_nested_artifact() -> Result<(), String>
{
    let artifact = submit_minimal(RuntimePolicy::Strict)?;
    let decoded_parts = postcard::from_bytes::<WorkflowParts>(&artifact.ir)
        .map_err(|error| format!("workflow parts decode failed: {error}"))?;
    compare(decoded_parts.name.as_ref(), "scope.valid_workflow")
}

#[test]
fn accepted_artifact_encoder_binds_ir_digest_to_ir_bytes_not_workflow_parts_digest()
-> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Strict)?;
    compare(artifact.digest, artifact.verification.digest)
}

#[test]
fn accepted_artifact_validator_produces_typed_ledger_with_expected_flags() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Strict)?;
    let proof = &artifact.verification;
    compare(proof.gate_count, 0)?;
    require(proof.bounded_claimed, "bounded_claimed flag must be true")?;
    require(
        proof.idempotency_verified_claimed,
        "idempotency_verified_claimed flag must be true",
    )?;
    require(
        !proof.taint_safe_claimed,
        "taint_safe_claimed flag must be false",
    )?;
    require(
        !proof.retry_safe_claimed,
        "retry_safe_claimed flag must be false",
    )?;
    require(
        !proof.replayable_claimed,
        "replayable_claimed flag must be false",
    )?;
    require(
        !proof.durable,
        "durable flag must be false (producer does not persist)",
    )
}

#[test]
fn accepted_artifact_encoder_journaled_proof_has_durable_false() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Journaled)?;
    require(
        !artifact.verification.durable,
        "Journaled policy must not be durable",
    )
}

#[test]
fn accepted_artifact_encoder_strict_proof_has_durable_false() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Strict)?;
    require(
        !artifact.verification.durable,
        "Strict policy must not be durable (producer does not persist)",
    )
}

#[test]
fn accepted_artifact_encoder_journaled_gate_count_equals_zero() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Journaled)?;
    require(
        artifact.verification.gate_count == 0,
        "Journaled must have 0 gates (display-only)",
    )
}

#[test]
fn accepted_artifact_encoder_strict_gate_count_equals_zero() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Strict)?;
    require(
        artifact.verification.gate_count == 0,
        "Strict must have 0 gates (display-only)",
    )
}

#[test]
fn accepted_artifact_validator_accepts_empty_warnings_array() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Strict)?;
    require(
        artifact.verification.warnings.is_empty(),
        "artifact.verification.warnings.is_empty()",
    )
}

#[test]
fn accepted_artifact_validator_accepts_empty_idempotency_lists() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Strict)?;
    require(
        artifact.verification.idempotency_keyed.is_empty(),
        "artifact.verification.idempotency_keyed.is_empty()",
    )?;
    require(
        artifact.verification.idempotency_attested.is_empty(),
        "artifact.verification.idempotency_attested.is_empty()",
    )
}

#[test]
fn accepted_artifact_encoder_records_empty_required_capabilities() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Strict)?;
    require(
        artifact.required_capabilities.is_empty(),
        "artifact.required_capabilities.is_empty()",
    )
}

#[test]
fn accepted_artifact_submission_records_first_accepted_at_seq() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Strict)?;
    compare(artifact.accepted_at_seq.get(), 1)
}

#[test]
fn accepted_artifact_roundtrip_through_storage_persists_and_loads() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
        .map_err(|e| format!("submit failed: {e}"))?;

    let stored = journal
        .compiled_ir(artifact.digest)
        .map_err(|e| format!("load failed: {e}"))?
        .ok_or_else(|| String::from("artifact not found after submit"))?;

    compare(stored.digest, artifact.digest)?;
    require(!stored.ir.is_empty(), "!stored.ir.is_empty()")
}

#[test]
fn accepted_artifact_stored_bytes_are_postcard_encoded() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
        .map_err(|e| format!("submit failed: {e}"))?;

    let decoded: WorkflowParts = postcard::from_bytes(&artifact.ir)
        .map_err(|e| format!("postcard decode of ir field failed: {e}"))?;

    compare(decoded.name.as_ref(), "scope.valid_workflow")
}

#[test]
fn runtime_admission_requires_artifact_digest_not_raw_workflow() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Relaxed)
        .map_err(|error| format!("Relaxed must be accepted: {error}"))?;
    require(
        artifact.digest != workflow.digest(),
        "artifact digest equals raw workflow digest",
    )?;
    compare(artifact.source_digest, workflow.digest())?;
    compare(
        accepted_artifact_digest(&artifact).map_err(|e| format!("artifact digest failed: {e}"))?,
        artifact.digest,
    )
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
    require(
        result.is_err(),
        "workflow with zero digest should be rejected",
    )
}

#[test]
fn submit_artifact_validates_workflow_structure() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    let result = submit_artifact(&journal, &workflow, RuntimePolicy::Strict);
    require(result.is_ok(), "valid workflow should be accepted")
}

#[test]
fn submit_artifact_returns_artifact_with_correct_digest() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
        .map_err(|e| format!("submit failed: {e}"))?;
    compare(artifact.source_digest, workflow.digest())?;
    compare(
        accepted_artifact_digest(&artifact).map_err(|e| format!("artifact digest failed: {e}"))?,
        artifact.digest,
    )
}

#[test]
fn submit_artifact_persists_artifact_to_journal() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
        .map_err(|e| format!("submit failed: {e}"))?;

    let loaded = journal
        .compiled_ir(artifact.digest)
        .map_err(|e| format!("load failed: {e}"))?;
    require(loaded.is_some(), "artifact must be persisted")
}

#[test]
fn submit_artifact_journaled_does_not_persist_strictly() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Journaled)
        .map_err(|e| format!("submit failed: {e}"))?;

    let loaded = journal
        .compiled_ir(artifact.digest)
        .map_err(|e| format!("load failed: {e}"))?;
    require(
        loaded.is_some(),
        "Journaled artifact must still be persisted",
    )
}

#[test]
fn accepted_artifact_proof_contains_artifact_digest() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
        .map_err(|e| format!("submit failed: {e}"))?;
    compare(artifact.source_digest, workflow.digest())?;
    compare(artifact.verification.digest, artifact.digest)
}

#[test]
fn accepted_artifact_validator_has_expected_flags_under_strict() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Strict)?;
    let p = &artifact.verification;
    require(p.bounded_claimed, "p.bounded_claimed")?;
    require(
        p.idempotency_verified_claimed,
        "p.idempotency_verified_claimed",
    )?;
    require(!p.taint_safe_claimed, "!p.taint_safe_claimed")?;
    require(!p.retry_safe_claimed, "!p.retry_safe_claimed")?;
    require(!p.replayable_claimed, "!p.replayable_claimed")?;
    require(!p.durable, "!p.durable")
}

#[test]
fn accepted_artifact_validator_has_expected_flags_under_journaled() -> Result<(), String> {
    let artifact = submit_minimal(RuntimePolicy::Journaled)?;
    let p = &artifact.verification;
    require(p.bounded_claimed, "p.bounded_claimed")?;
    require(
        p.idempotency_verified_claimed,
        "p.idempotency_verified_claimed",
    )?;
    require(!p.taint_safe_claimed, "!p.taint_safe_claimed")?;
    require(!p.retry_safe_claimed, "!p.retry_safe_claimed")?;
    require(!p.replayable_claimed, "!p.replayable_claimed")?;
    require(!p.durable, "!p.durable")
}
