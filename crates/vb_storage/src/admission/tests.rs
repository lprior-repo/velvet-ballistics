use crate::admission::*;
use crate::error::JournalError;
use vb_core::workflow::{ResourceContract, SecretResultPolicy, node};
#[path = "evidence_test_support.rs"]
mod evidence_test_support;
use evidence_test_support::{action_workflow, assert_checked, assert_declarations};

#[test]
fn verification_warning_display_formats_gate_code_message() {
    let warning = VerificationWarning {
        code: 42,
        message: Box::from("deprecated action kind"),
        gate: 3,
    };
    assert_eq!(format!("{warning}"), "gate 3: [42] deprecated action kind");
}

#[test]
fn verification_warning_equality_works() {
    let a = VerificationWarning {
        code: 1,
        message: Box::from("alpha"),
        gate: 2,
    };
    let b = VerificationWarning {
        code: 1,
        message: Box::from("alpha"),
        gate: 2,
    };
    assert_eq!(a, b);
}

#[test]
fn verification_warning_inequality_different_code() {
    let a = VerificationWarning {
        code: 1,
        message: Box::from("alpha"),
        gate: 2,
    };
    let b = VerificationWarning {
        code: 99,
        message: Box::from("alpha"),
        gate: 2,
    };
    assert_ne!(a, b);
}

#[test]
fn verification_warning_inequality_different_gate() {
    let a = VerificationWarning {
        code: 1,
        message: Box::from("alpha"),
        gate: 1,
    };
    let b = VerificationWarning {
        code: 1,
        message: Box::from("alpha"),
        gate: 13,
    };
    assert_ne!(a, b);
}

#[test]
fn verification_proof_new_initializes_empty_warnings() -> crate::test_assertions::TestResult {
    let digest = vb_core::WorkflowDigest::from_bytes([0u8; 32]);
    let proof = VerificationProof::new(digest, 2, true);
    check_condition!(proof.warnings.is_empty());
    check_assert_eq!(proof.gate_count, 0);
    check_assert_eq!(proof.durable, false);
    check_assert_eq!(
        proof.evidence,
        vb_core::artifact::ArtifactEvidence::Unverified
    );
    Ok(())
}

#[test]
fn verification_proof_warnings_can_be_populated() -> crate::test_assertions::TestResult {
    let digest = vb_core::WorkflowDigest::from_bytes([0u8; 32]);
    let mut proof = VerificationProof::new(digest, 5, false);
    proof.warnings.push(VerificationWarning {
        code: 100,
        message: Box::from("soft check advisory"),
        gate: 7,
    });
    proof.warnings.push(VerificationWarning {
        code: 200,
        message: Box::from("boundary advisory"),
        gate: 11,
    });
    check_assert_eq!(proof.warnings.len(), 2);
    check_assert_eq!(
        proof
            .warnings
            .first()
            .ok_or("proof.warnings fixture index out of range")?
            .gate,
        7
    );
    check_assert_eq!(
        proof
            .warnings
            .get(1)
            .ok_or("proof.warnings fixture index out of range")?
            .code,
        200
    );
    Ok(())
}

#[test]
fn verification_warning_clone_preserves_fields() {
    let original = VerificationWarning {
        code: 55,
        message: Box::from("cloneable warning"),
        gate: 9,
    };
    let cloned = original.clone();
    assert_eq!(original, cloned);
    assert_eq!(cloned.code, 55);
    assert_eq!(&*cloned.message, "cloneable warning");
    assert_eq!(cloned.gate, 9);
}

#[test]
fn is_valid_rejects_gate_zero() {
    let w = VerificationWarning {
        code: 1,
        message: Box::from("zero gate"),
        gate: 0,
    };
    assert!(!w.is_valid());
}

#[test]
fn is_valid_accepts_gate_one() {
    let w = VerificationWarning {
        code: 1,
        message: Box::from("min gate"),
        gate: VerificationWarning::MIN_GATE,
    };
    assert!(w.is_valid());
}

#[test]
fn is_valid_accepts_gate_two() {
    let w = VerificationWarning {
        code: 1,
        message: Box::from("max gate"),
        gate: VerificationWarning::MAX_GATE,
    };
    assert!(w.is_valid());
}

#[test]
fn is_valid_accepts_gate_fourteen() {
    let w = VerificationWarning {
        code: 1,
        message: Box::from("within gate range"),
        gate: 14,
    };
    assert!(w.is_valid());
}

struct TestJournal {
    path: std::path::PathBuf,
    journal: crate::FjallJournal,
}

impl Drop for TestJournal {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.path) {
            std::hint::black_box(error.kind());
        }
    }
}

impl std::ops::Deref for TestJournal {
    type Target = crate::FjallJournal;
    fn deref(&self) -> &Self::Target {
        &self.journal
    }
}

fn temp_journal() -> Result<TestJournal, JournalError> {
    let dir = tempfile::tempdir().map_err(|_| JournalError::ArtifactMalformed)?;
    let path = dir.keep();
    let journal = crate::FjallJournal::open(&path, None)?;
    Ok(TestJournal { path, journal })
}

fn minimal_workflow() -> Result<vb_core::CompiledWorkflow, String> {
    use vb_core::value::ConstValue;
    use vb_core::workflow::{ResourceContract, WorkflowParts};
    use vb_core::{CompiledNodeKind, CompiledWorkflow, ConstIdx, SlotIdx, StepIdx, WorkflowDigest};

    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::<str>::from("test_admission"),
        input_slots: Box::new([]),
        digest: WorkflowDigest::from_bytes([0u8; 32]),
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

    let hash_bytes =
        postcard::to_allocvec(&parts).map_err(|e| format!("serialize parts for digest: {e}"))?;
    let computed = blake3::hash(&hash_bytes);
    parts.digest = WorkflowDigest::from_bytes(computed.into());

    CompiledWorkflow::try_from_parts(parts).map_err(|e| e.to_string())
}

fn compiled_record_digest(
    workflow: &vb_core::CompiledWorkflow,
) -> Result<vb_core::WorkflowDigest, String> {
    let bytes = postcard::to_allocvec(&workflow.to_parts())
        .map_err(|e| format!("serialize compiled workflow parts: {e}"))?;
    Ok(vb_core::WorkflowDigest::from_bytes(
        blake3::hash(&bytes).into(),
    ))
}

#[test]
fn submit_artifact_relaxed_persists_and_returns_artifact() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = minimal_workflow()?;
    let result = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Relaxed)
        .map_err(|e| format!("submit_artifact(relaxed) failed: {e}"))?;

    check_assert_eq!(
        result.source_digest,
        workflow.digest(),
        "source digest must match workflow digest"
    );
    check_assert_eq!(
        accepted_artifact_digest(&result).map_err(|e| format!("artifact digest: {e}"))?,
        result.digest,
        "artifact digest must match the canonical envelope digest"
    );

    check_assert_eq!(result.verification.gate_count, 0, "relaxed must skip gates");
    check_condition!(!result.verification.durable, "relaxed must not be durable");

    check_assert_eq!(
        result.verification.digest,
        result.digest,
        "proof digest must match artifact digest"
    );

    check_condition!(!result.ir.is_empty(), "compiled IR bytes must not be empty");

    let loaded = journal
        .compiled_ir(result.digest)
        .map_err(|e| format!("compiled_ir read failed: {e}"))?;
    check_condition!(loaded.is_some(), "artifact must be readable after submit");
    Ok(())
}

#[test]
fn submit_artifact_relaxed_performs_immediate_live_readback() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = minimal_workflow()?;

    let artifact = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Relaxed)
        .map_err(|e| format!("submit_artifact(relaxed) failed: {e}"))?;

    check_assert_eq!(
        artifact.source_digest,
        workflow.digest(),
        "accepted artifact source digest must match workflow digest"
    );
    check_assert_eq!(artifact.verification.digest, artifact.digest);

    check_assert_eq!(
        artifact.verification.gate_count,
        0,
        "relaxed verification must skip all gates"
    );
    check_condition!(
        !artifact.verification.durable,
        "relaxed verification must not be durable"
    );

    let stored = journal
        .compiled_ir(artifact.digest)
        .map_err(|e| format!("compiled_ir live readback failed: {e}"))?;
    let record = stored.ok_or_else(|| {
        String::from("live readback returned None — Relaxed must persist and read back")
    })?;

    check_assert_eq!(
        record.digest,
        artifact.digest,
        "stored CompiledIrRecord digest must match accepted artifact digest"
    );
    check_condition!(
        !record.ir.is_empty(),
        "stored CompiledIrRecord ir bytes must be non-empty (postcard AcceptedArtifact)"
    );

    let decoded: AcceptedArtifact = postcard::from_bytes(&record.ir)
        .map_err(|e| format!("postcard decode of stored artifact failed: {e}"))?;
    check_assert_eq!(
        decoded.digest,
        artifact.digest,
        "decoded artifact digest must match accepted artifact digest"
    );
    check_assert_eq!(decoded.source_digest, workflow.digest());
    check_assert_eq!(
        decoded.verification.gate_count,
        0,
        "decoded artifact must reflect Relaxed gate count"
    );
    Ok(())
}

#[test]
fn submit_artifact_journaled_has_independently_checked_evidence() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| e.to_string())?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Journaled)
        .map_err(|e| e.to_string())?;
    assert_checked(&artifact, vb_core::RuntimePolicy::Journaled)?;
    check_assert_eq!(artifact.source_digest, workflow.digest());
    Ok(())
}

#[test]
fn strict_submission_returns_checked_metadata_after_persistence() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| e.to_string())?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Strict)
        .map_err(|e| e.to_string())?;
    assert_checked(&artifact, vb_core::RuntimePolicy::Strict)?;
    let stored = journal
        .compiled_ir(artifact.digest)
        .map_err(|e| e.to_string())?
        .ok_or("missing artifact after strict persistence")?;
    check_assert_eq!(
        postcard::from_bytes::<AcceptedArtifact>(&stored.ir).map_err(|e| e.to_string())?,
        artifact
    );
    Ok(())
}

#[test]
fn submit_artifact_journaled_roundtrip_bytes_match() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = minimal_workflow()?;

    let result = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Journaled)
        .map_err(|e| format!("submit failed: {e}"))?;

    let loaded = journal
        .compiled_ir(result.digest)
        .map_err(|e| format!("read failed: {e}"))?;
    let record = loaded.ok_or_else(|| String::from("artifact not found after submit"))?;
    check_assert_eq!(record.digest, result.digest, "stored digest must match");
    Ok(())
}

#[test]
fn admit_compiled_artifact_succeeds_for_valid_workflow() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = minimal_workflow()?;

    let digest = admit_compiled_artifact(&journal, &workflow)
        .map_err(|e| format!("admit_compiled_artifact failed: {e}"))?;
    let expected = compiled_record_digest(&workflow)?;

    check_assert_eq!(
        digest,
        expected,
        "returned digest must match compiled payload digest"
    );

    let loaded = journal
        .compiled_ir(digest)
        .map_err(|e| format!("read failed: {e}"))?;
    check_condition!(loaded.is_some(), "artifact must be stored after admission");
    Ok(())
}

#[test]
fn admit_compiled_artifact_idempotent() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = minimal_workflow()?;

    let digest_a = admit_compiled_artifact(&journal, &workflow)
        .map_err(|e| format!("first admit failed: {e}"))?;
    let digest_b = admit_compiled_artifact(&journal, &workflow)
        .map_err(|e| format!("second admit failed: {e}"))?;

    check_assert_eq!(
        digest_a,
        digest_b,
        "idempotent admission must return same digest"
    );
    Ok(())
}

#[test]
fn accepted_artifact_fields_are_populated() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = minimal_workflow()?;

    let artifact = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Relaxed)
        .map_err(|e| format!("submit failed: {e}"))?;

    check_assert_eq!(
        artifact.accepted_at_seq.get(),
        1,
        "accepted_at_seq must be 1"
    );
    check_condition!(
        artifact.required_capabilities.is_empty(),
        "minimal workflow has no capabilities"
    );
    Ok(())
}

#[test]
fn prepared_artifact_carries_current_ir_version() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Relaxed)
        .map_err(|e| format!("submit failed: {e}"))?;
    check_assert_eq!(
        artifact.artifact_version,
        crate::compat::CURRENT_IR_VERSION,
        "admission must stamp the current IR version"
    );
    check_assert_eq!(
        artifact.artifact_version,
        crate::compat::SchemaVersion::new(2, 0, 0),
        "current IR version is 2.0.0"
    );
    Ok(())
}

#[test]
fn submit_artifact_persists_non_empty_required_capabilities_when_contract_requires_capability()
-> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = action_workflow(&[vb_core::ActionId::new(0)])?;
    let required = vb_core::capability::Capability::new(
        Box::<str>::from("network.github"),
        vb_core::ActionId::new(0),
    );
    let contract = vb_core::action::ActionContract {
        id: vb_core::ActionId::new(0),
        name: vb_core::action::ActionName::new("test-action").map_err(|e| e.to_string())?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 2048,
        timeout_ms: 1000,
        idempotency: vb_core::action::Idempotency::IdempotentExternal,
        side_effect: vb_core::action::SideEffect::Writes,
        retry_safety: vb_core::action::RetrySafety::KeyRequired,
        required_capabilities: Box::new([required.clone()]),
    };

    let artifact = submit_artifact_with_contracts(
        &journal,
        &workflow,
        vb_core::RuntimePolicy::Journaled,
        &[contract],
    )
    .map_err(|e| format!("submit_artifact_with_contracts failed: {e}"))?;
    let loaded = journal
        .compiled_ir(artifact.digest)
        .map_err(|e| format!("compiled_ir read failed: {e}"))?
        .ok_or_else(|| String::from("persisted artifact not found"))?;
    let decoded: AcceptedArtifact = postcard::from_bytes(&loaded.ir)
        .map_err(|e| format!("decode accepted artifact failed: {e}"))?;

    check_assert_eq!(
        artifact.required_capabilities.as_ref(),
        std::slice::from_ref(&required)
    );
    check_assert_eq!(decoded.required_capabilities.as_ref(), &[required]);
    Ok(())
}

#[test]
fn submit_artifact_carries_idempotency_evidence_from_contracts() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = action_workflow(&[vb_core::ActionId::new(0)])?;
    let action = vb_core::ActionId::new(0);
    let contract = vb_core::action::ActionContract {
        id: action,
        name: vb_core::action::ActionName::new("test-action").map_err(|e| e.to_string())?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 2048,
        timeout_ms: 1000,
        idempotency: vb_core::action::Idempotency::IdempotentExternal,
        side_effect: vb_core::action::SideEffect::Writes,
        retry_safety: vb_core::action::RetrySafety::KeyRequired,
        required_capabilities: Box::new([]),
    };

    let artifact = submit_artifact_with_contracts(
        &journal,
        &workflow,
        vb_core::RuntimePolicy::Journaled,
        &[contract],
    )
    .map_err(|e| format!("submit_artifact_with_contracts failed: {e}"))?;

    check_condition!(artifact.verification.idempotency_verified_claimed);
    assert_declarations(&artifact, &[action])?;
    Ok(())
}

#[test]
fn sa013_relaxed_carries_idempotency_evidence_from_contracts() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = action_workflow(&[vb_core::ActionId::new(0)])?;
    let action = vb_core::ActionId::new(0);
    let contract = vb_core::action::ActionContract {
        id: action,
        name: vb_core::action::ActionName::new("sa013-relaxed").map_err(|e| e.to_string())?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 2048,
        timeout_ms: 1000,
        idempotency: vb_core::action::Idempotency::IdempotentExternal,
        side_effect: vb_core::action::SideEffect::Writes,
        retry_safety: vb_core::action::RetrySafety::KeyRequired,
        required_capabilities: Box::new([]),
    };

    let artifact = submit_artifact_with_contracts(
        &journal,
        &workflow,
        vb_core::RuntimePolicy::Relaxed,
        &[contract],
    )
    .map_err(|e| format!("submit_artifact_with_contracts(relaxed) failed: {e}"))?;

    check_condition!(artifact.verification.idempotency_verified_claimed);
    assert_declarations(&artifact, &[action])?;
    Ok(())
}

#[test]
fn sa013_relaxed_and_journaled_idempotency_evidence_parity() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = action_workflow(&[vb_core::ActionId::new(0), vb_core::ActionId::new(1)])?;
    let action_a = vb_core::ActionId::new(0);
    let action_b = vb_core::ActionId::new(1);
    let build_contract = |id: vb_core::ActionId,
                          name: &'static str|
     -> Result<vb_core::action::ActionContract, String> {
        Ok(vb_core::action::ActionContract {
            id,
            name: vb_core::action::ActionName::new(name).map_err(|e| e.to_string())?,
            input_slot_count: 1,
            output_slot_count: 1,
            max_input_bytes: 1024,
            max_output_bytes: 2048,
            timeout_ms: 1000,
            idempotency: vb_core::action::Idempotency::IdempotentExternal,
            side_effect: vb_core::action::SideEffect::Writes,
            retry_safety: vb_core::action::RetrySafety::KeyRequired,
            required_capabilities: Box::new([]),
        })
    };
    let build_pure_contract = |id: vb_core::ActionId,
                               name: &'static str|
     -> Result<vb_core::action::ActionContract, String> {
        Ok(vb_core::action::ActionContract {
            id,
            name: vb_core::action::ActionName::new(name).map_err(|e| e.to_string())?,
            input_slot_count: 1,
            output_slot_count: 1,
            max_input_bytes: 1024,
            max_output_bytes: 2048,
            timeout_ms: 1000,
            idempotency: vb_core::action::Idempotency::IdempotentExternal,
            side_effect: vb_core::action::SideEffect::None,
            retry_safety: vb_core::action::RetrySafety::Safe,
            required_capabilities: Box::new([]),
        })
    };
    let relaxed_contracts = [
        build_contract(action_a, "sa013-parity-relaxed-a")?,
        build_pure_contract(action_b, "sa013-parity-relaxed-b")?,
    ];
    let journaled_contracts = [
        build_contract(action_a, "sa013-parity-journaled-a")?,
        build_pure_contract(action_b, "sa013-parity-journaled-b")?,
    ];

    let relaxed = submit_artifact_with_contracts(
        &journal,
        &workflow,
        vb_core::RuntimePolicy::Relaxed,
        &relaxed_contracts,
    )
    .map_err(|e| format!("submit_artifact_with_contracts(relaxed) failed: {e}"))?;
    let journaled = submit_artifact_with_contracts(
        &journal,
        &workflow,
        vb_core::RuntimePolicy::Journaled,
        &journaled_contracts,
    )
    .map_err(|e| format!("submit_artifact_with_contracts(journaled) failed: {e}"))?;

    assert_declarations(&relaxed, &[action_a, action_b])?;
    assert_declarations(&journaled, &[action_a, action_b])?;
    check_assert_eq!(
        relaxed.verification.idempotency_keyed.as_ref(),
        journaled.verification.idempotency_keyed.as_ref(),
        "relaxed and journaled must surface identical idempotency_keyed arrays"
    );
    check_assert_eq!(
        relaxed.verification.idempotency_attested.as_ref(),
        journaled.verification.idempotency_attested.as_ref(),
        "relaxed and journaled must surface identical idempotency_attested arrays"
    );
    Ok(())
}

#[test]
fn submit_artifact_rejects_failed_idempotency_contract() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = action_workflow(&[vb_core::ActionId::new(0)])?;
    let contract = vb_core::action::ActionContract {
        id: vb_core::ActionId::new(0),
        name: vb_core::action::ActionName::new("test-action").map_err(|e| e.to_string())?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 2048,
        timeout_ms: 1000,
        idempotency: vb_core::action::Idempotency::DeterministicPure,
        side_effect: vb_core::action::SideEffect::Writes,
        retry_safety: vb_core::action::RetrySafety::Safe,
        required_capabilities: Box::new([]),
    };

    let result = submit_artifact_with_contracts(
        &journal,
        &workflow,
        vb_core::RuntimePolicy::Journaled,
        &[contract],
    );

    check_condition!(matches!(result, Err(JournalError::ArtifactMalformed)));
    Ok(())
}

#[test]
fn verification_proof_serde_roundtrip() -> Result<(), String> {
    let digest = vb_core::WorkflowDigest::from_bytes([0xAA_u8; 32]);
    let mut proof = VerificationProof::new(digest, 3, true);
    proof.warnings.push(VerificationWarning {
        code: 7,
        message: Box::from("test warning"),
        gate: 5,
    });

    let serialized = postcard::to_allocvec(&proof).map_err(|e| format!("serialize failed: {e}"))?;
    let deserialized: VerificationProof =
        postcard::from_bytes(&serialized).map_err(|e| format!("deserialize failed: {e}"))?;

    check_assert_eq!(proof, deserialized, "proof must survive serde roundtrip");
    Ok(())
}

#[test]
fn accepted_artifact_serde_roundtrip() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = minimal_workflow()?;

    let artifact = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Journaled)
        .map_err(|e| format!("submit failed: {e}"))?;

    let serialized =
        postcard::to_allocvec(&artifact).map_err(|e| format!("serialize failed: {e}"))?;
    let deserialized: AcceptedArtifact =
        postcard::from_bytes(&serialized).map_err(|e| format!("deserialize failed: {e}"))?;

    check_assert_eq!(
        artifact,
        deserialized,
        "artifact must survive serde roundtrip"
    );
    Ok(())
}

#[test]
fn every_prepared_artifact_policy_uses_checked_evidence() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| e.to_string())?;
    for policy in [
        vb_core::RuntimePolicy::Relaxed,
        vb_core::RuntimePolicy::Journaled,
    ] {
        let artifact =
            submit_artifact(&journal, &minimal_workflow()?, policy).map_err(|e| e.to_string())?;
        assert_checked(&artifact, policy)?;
    }
    Ok(())
}

#[test]
fn strict_and_journaled_bind_their_actual_requested_policies() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| e.to_string())?;
    let workflow = minimal_workflow()?;
    let journaled = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Journaled)
        .map_err(|e| e.to_string())?;
    let strict = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Strict)
        .map_err(|e| e.to_string())?;
    assert_checked(&journaled, vb_core::RuntimePolicy::Journaled)?;
    assert_checked(&strict, vb_core::RuntimePolicy::Strict)?;
    check_assert_ne!(journaled.digest, strict.digest);
    check_condition!(matches!(
        verify_accepted_artifact_for_policy(&journaled, vb_core::RuntimePolicy::Strict),
        Err(JournalError::ArtifactMalformed)
    ));
    Ok(())
}

#[test]
fn sa009_relaxed_rejects_silent_persistence_failure() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = minimal_workflow()?;

    journal.fail_next_compiled_ir_readback_for_test();

    let result = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Relaxed);

    check_condition!(
        matches!(result, Err(JournalError::ArtifactMalformed)),
        "Relaxed branch must surface a silent persistence failure as ArtifactMalformed, got {result:?}"
    );
    Ok(())
}

#[test]
fn sa009_journaled_rejects_silent_persistence_failure() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = minimal_workflow()?;

    journal.fail_next_compiled_ir_readback_for_test();

    let result = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Journaled);

    check_condition!(
        matches!(result, Err(JournalError::ArtifactMalformed)),
        "Journaled branch must surface a silent persistence failure as ArtifactMalformed, got {result:?}"
    );
    Ok(())
}

#[test]
fn sa009_strict_rejects_silent_persistence_failure() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = minimal_workflow()?;

    journal.fail_next_compiled_ir_readback_for_test();

    let result = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Strict);

    check_condition!(
        matches!(result, Err(JournalError::ArtifactMalformed)),
        "Strict branch must surface a silent persistence failure as ArtifactMalformed, got {result:?}"
    );
    Ok(())
}

#[test]
fn sa009_relaxed_succeeds_after_failure_flag_consumed() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = minimal_workflow()?;

    journal.fail_next_compiled_ir_readback_for_test();
    let first = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Relaxed);
    check_condition!(
        matches!(first, Err(JournalError::ArtifactMalformed)),
        "first call with armed failure flag must fail closed"
    );

    let second = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Relaxed)
        .map_err(|e| format!("second submit_artifact(relaxed) failed: {e}"))?;
    check_assert_eq!(
        second.source_digest,
        workflow.digest(),
        "subsequent Relaxed submit must preserve workflow source digest once the failure flag is consumed"
    );
    check_assert_eq!(second.verification.digest, second.digest);
    Ok(())
}

#[test]
fn all_valid_gates_pass_is_valid() -> Result<(), String> {
    for gate in VerificationWarning::MIN_GATE..=VerificationWarning::MAX_GATE {
        let w = VerificationWarning {
            code: 1,
            message: Box::from("boundary test"),
            gate,
        };
        if !w.is_valid() {
            return Err(format!("gate {gate} should be valid"));
        }
    }
    Ok(())
}

#[test]
fn gate_values_outside_range_fail_is_valid() -> Result<(), String> {
    for gate in [0u8, 16, 20, 255] {
        let w = VerificationWarning {
            code: 1,
            message: Box::from("out of range test"),
            gate,
        };
        if w.is_valid() {
            return Err(format!("gate {gate} should be invalid"));
        }
    }
    Ok(())
}

#[test]
fn verification_warning_serde_roundtrip() -> Result<(), String> {
    let warning = VerificationWarning {
        code: 999,
        message: Box::from("serde test warning"),
        gate: 7,
    };
    let bytes = postcard::to_allocvec(&warning).map_err(|e| format!("serialize failed: {e}"))?;
    let back: VerificationWarning =
        postcard::from_bytes(&bytes).map_err(|e| format!("deserialize failed: {e}"))?;
    check_assert_eq!(warning, back);
    Ok(())
}

#[test]
fn constructor_never_mints_flags_from_a_gate_count() -> Result<(), String> {
    for gates in [0, 15, u8::MAX] {
        let proof =
            VerificationProof::new(vb_core::WorkflowDigest::from_bytes([0xAB; 32]), gates, true);
        check_assert_eq!(
            (
                proof.bounded_claimed,
                proof.taint_safe_claimed,
                proof.retry_safe_claimed,
                proof.idempotency_verified_claimed,
                proof.replayable_claimed,
                proof.durable
            ),
            (false, false, false, false, false, false)
        );
        check_assert_eq!(proof.gate_count, 0);
        check_assert_eq!(
            proof.evidence,
            vb_core::artifact::ArtifactEvidence::Unverified
        );
    }
    Ok(())
}

#[test]
fn constructor_never_treats_arbitrary_digests_as_proof() -> Result<(), String> {
    for bytes in [[0; 32], [0xFF; 32], [0x12; 32]] {
        let digest = vb_core::WorkflowDigest::from_bytes(bytes);
        let proof = VerificationProof::new(digest, 15, true);
        check_assert_eq!(proof.digest, digest);
        check_assert_eq!(
            (
                proof.bounded_claimed,
                proof.taint_safe_claimed,
                proof.retry_safe_claimed,
                proof.idempotency_verified_claimed,
                proof.replayable_claimed,
                proof.durable
            ),
            (false, false, false, false, false, false)
        );
        check_assert_eq!(
            proof.evidence,
            vb_core::artifact::ArtifactEvidence::Unverified
        );
    }
    Ok(())
}

#[test]
fn checked_submission_records_only_scoped_validation_claims() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| e.to_string())?;
    let artifact = submit_artifact(
        &journal,
        &minimal_workflow()?,
        vb_core::RuntimePolicy::Journaled,
    )
    .map_err(|e| e.to_string())?;
    assert_checked(&artifact, vb_core::RuntimePolicy::Journaled)?;
    check_assert_eq!(artifact.verification.bounded_claimed, true);
    check_assert_eq!(artifact.verification.idempotency_verified_claimed, true);
    check_assert_eq!(artifact.verification.retry_safe_claimed, false);
    Ok(())
}

#[test]
fn policy_buffer_fits_canonical_resource_contract() -> crate::test_assertions::TestResult {
    let contract = ResourceContract {
        max_steps: u16::MAX,
        max_slots: u16::MAX,
        max_constants: u16::MAX,
        max_accessors: u16::MAX,
        max_expressions: u16::MAX,
        max_expr_stack: u8::MAX,
        max_step_budget_per_tick: u64::MAX,
        max_transitions_per_tick: u64::MAX,
        max_input_bytes: u32::MAX,
        max_output_bytes: u32::MAX,
        max_blob_bytes: u64::MAX,
        max_ipc_payload_bytes: u32::MAX,
        max_retry_attempts: u16::MAX,
        max_fanout: u16::MAX,
        max_collect_items: u32::MAX,
        max_queue_depth: u32::MAX,
        max_journal_batch_bytes: u32::MAX,
        allows_secret_results: SecretResultPolicy::Allow,
    };

    let bound = resource_contract_policy_bytes_bound();
    let serialized = postcard::to_allocvec(&contract)?;

    check_condition!(
        serialized.len() <= bound,
        "vb-1rqz7.36: serialized ResourceContract ({} bytes) must fit in policy buffer ({} bytes)",
        serialized.len(),
        bound
    );
    Ok(())
}

#[test]
fn compute_policy_digest_succeeds_and_yields_nonzero_digest() -> crate::test_assertions::TestResult
{
    use crate::admission::compute_policy_digest;

    let _journal = match temp_journal() {
        Ok(j) => j,
        Err(e) => return Err(format!("journal open failed: {e}").into()),
    };
    let workflow = match minimal_workflow() {
        Ok(w) => w,
        Err(e) => return Err(format!("workflow build failed: {e}").into()),
    };

    let digest = match compute_policy_digest(&workflow) {
        Ok(d) => d,
        Err(e) => {
            return Err(
                format!("compute_policy_digest must succeed for canonical workflow: {e}").into(),
            );
        }
    };

    let bytes: [u8; 32] = digest.as_bytes();
    check_condition!(
        bytes.iter().any(|b| *b != 0),
        "compute_policy_digest must yield a non-zero digest for a non-empty ResourceContract, \
         got all-zero digest (regression guard)"
    );

    let digest_again = match compute_policy_digest(&workflow) {
        Ok(d) => d,
        Err(e) => {
            return Err(format!("second compute_policy_digest call must succeed: {e}").into());
        }
    };
    check_assert_eq!(
        digest,
        digest_again,
        "compute_policy_digest must be deterministic across calls"
    );

    let zero = vb_core::WorkflowDigest::from_bytes([0u8; 32]);
    check_assert_ne!(
        digest,
        zero,
        "compute_policy_digest must not collide with the zero sentinel"
    );
    Ok(())
}

#[test]
fn admission_postcard_encode_failed_surfaces_typed_variant() -> crate::test_assertions::TestResult {
    use vb_core::workflow::ResourceContract;

    let mut zero_len_buffer: [u8; 0] = [];
    let to_slice_result = postcard::to_slice(&ResourceContract::DEFAULT, &mut zero_len_buffer);
    let source_err = to_slice_result
        .err()
        .ok_or("zero-length buffer must fail to_slice")?;

    let journal_err: JournalError =
        match postcard::to_slice(&ResourceContract::DEFAULT, &mut zero_len_buffer) {
            Ok(_) => return Err("zero-length buffer must not succeed".into()),
            Err(e) => JournalError::PostcardEncodeFailed(e),
        };

    match &journal_err {
        JournalError::PostcardEncodeFailed(inner) => {
            check_assert_eq!(
                *inner,
                source_err,
                "PostcardEncodeFailed must preserve the source postcard::Error"
            );
        }
        other => return Err(format!("expected PostcardEncodeFailed, got {other:?}").into()),
    }

    check_assert_ne!(
        journal_err.diagnostic_code(),
        JournalError::ARTIFACT_MALFORMED_CODE,
        "PostcardEncodeFailed must NOT collapse into the ArtifactMalformed bucket"
    );
    check_assert_eq!(
        journal_err.diagnostic_code(),
        JournalError::POSTCARD_ENCODE_FAILED_CODE,
        "PostcardEncodeFailed must map to its own diagnostic code (0x4032)"
    );

    let rendered = format!("{journal_err}");
    check_condition!(
        rendered.contains("serialize") || rendered.contains("postcard"),
        "PostcardEncodeFailed Display must mention the inner error category, got: {rendered:?}"
    );

    let encode_err = JournalError::Encode(postcard::Error::SerializeBufferFull);
    let journal_is_postcard_encode = matches!(journal_err, JournalError::PostcardEncodeFailed(_));
    let journal_is_encode = matches!(journal_err, JournalError::Encode(_));
    check_assert_eq!(
        journal_is_postcard_encode,
        true,
        "journal_err must be PostcardEncodeFailed"
    );
    check_assert_eq!(
        journal_is_encode,
        false,
        "PostcardEncodeFailed must remain a distinct variant from Encode"
    );
    check_assert_ne!(
        journal_err.diagnostic_code(),
        encode_err.diagnostic_code(),
        "PostcardEncodeFailed and Encode must have distinct diagnostic codes"
    );

    let from_postcard: JournalError = postcard::Error::SerializeBufferFull.into();
    let from_postcard_is_encode = matches!(from_postcard, JournalError::Encode(_));
    check_assert_eq!(
        from_postcard_is_encode,
        true,
        "`From<postcard::Error>` for `JournalError` must continue to produce the Encode variant"
    );
    Ok(())
}
#[test]
fn payload_tag_classifies_prepared_artifact_as_accepted() -> Result<(), String> {
    let workflow = minimal_workflow()?;
    let artifact = prepare_compiled_artifact(&workflow, vb_core::RuntimePolicy::Strict, &[])
        .map_err(|e| format!("prepare failed: {e}"))?;
    check_assert_eq!(
        classify_accepted_artifact(&artifact),
        PayloadTag::AcceptedArtifact
    );
    check_condition!(is_strict_accepted_artifact_tag(classify_accepted_artifact(
        &artifact
    )));
    Ok(())
}

#[test]
fn payload_tag_classifies_legacy_version_as_legacy_compiled_ir() -> Result<(), String> {
    let workflow = minimal_workflow()?;
    let mut artifact = prepare_compiled_artifact(&workflow, vb_core::RuntimePolicy::Strict, &[])
        .map_err(|e| format!("prepare failed: {e}"))?;
    artifact.artifact_version = crate::compat::SchemaVersion::new(1, 0, 0);
    check_assert_eq!(
        classify_accepted_artifact(&artifact),
        PayloadTag::LegacyCompiledIr
    );
    check_condition!(!is_strict_accepted_artifact_tag(
        classify_accepted_artifact(&artifact)
    ));
    Ok(())
}

#[test]
fn strict_predicate_admits_only_accepted_artifact_tag() {
    assert!(is_strict_accepted_artifact_tag(
        PayloadTag::AcceptedArtifact
    ));
    assert!(!is_strict_accepted_artifact_tag(
        PayloadTag::RawWorkflowParts
    ));
    assert!(!is_strict_accepted_artifact_tag(
        PayloadTag::LegacyCompiledIr
    ));
    assert!(!is_strict_accepted_artifact_tag(PayloadTag::Malformed));
}

#[test]
fn submit_artifact_strict_returns_accepted_artifact_tag() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = minimal_workflow()?;
    let artifact = submit_artifact(&journal, &workflow, vb_core::RuntimePolicy::Strict)
        .map_err(|e| format!("submit_artifact(strict) failed: {e}"))?;
    check_assert_eq!(
        classify_accepted_artifact(&artifact),
        PayloadTag::AcceptedArtifact
    );
    Ok(())
}

#[test]
fn submit_prepared_strict_accepts_current_version() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = minimal_workflow()?;
    let artifact = prepare_compiled_artifact(&workflow, vb_core::RuntimePolicy::Strict, &[])
        .map_err(|e| format!("prepare failed: {e}"))?;
    let submitted = submit_prepared_artifact(&journal, artifact, vb_core::RuntimePolicy::Strict)
        .map_err(|e| format!("submit_prepared_artifact(strict) failed: {e}"))?;
    check_assert_eq!(
        classify_accepted_artifact(&submitted),
        PayloadTag::AcceptedArtifact
    );
    let stored = journal
        .compiled_ir(submitted.digest)
        .map_err(|e| format!("compiled_ir read failed: {e}"))?;
    check_condition!(stored.is_some(), "artifact must be readable after submit");
    Ok(())
}

#[test]
fn submit_prepared_strict_rejects_legacy_version() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = minimal_workflow()?;
    let mut artifact = prepare_compiled_artifact(&workflow, vb_core::RuntimePolicy::Strict, &[])
        .map_err(|e| format!("prepare failed: {e}"))?;
    artifact.artifact_version = crate::compat::SchemaVersion::new(1, 0, 0);
    check_assert_eq!(
        classify_accepted_artifact(&artifact),
        PayloadTag::LegacyCompiledIr
    );
    let digest = artifact.digest;
    let result = submit_prepared_artifact(&journal, artifact, vb_core::RuntimePolicy::Strict);
    check_condition!(
        matches!(result, Err(JournalError::ArtifactMalformed)),
        "Strict submit of a legacy-version artifact must reject as ArtifactMalformed, got {result:?}"
    );
    let stored = journal
        .compiled_ir(digest)
        .map_err(|e| format!("compiled_ir read failed: {e}"))?;
    check_condition!(stored.is_none(), "rejected artifact must not be persisted");
    Ok(())
}

#[test]
fn submit_prepared_relaxed_accepts_legacy_version() -> Result<(), String> {
    let journal = temp_journal().map_err(|e| format!("journal open failed: {e}"))?;
    let workflow = minimal_workflow()?;
    let mut artifact = prepare_compiled_artifact(&workflow, vb_core::RuntimePolicy::Strict, &[])
        .map_err(|e| format!("prepare failed: {e}"))?;
    artifact.artifact_version = crate::compat::SchemaVersion::new(1, 0, 0);
    let submitted = submit_prepared_artifact(&journal, artifact, vb_core::RuntimePolicy::Relaxed)
        .map_err(|e| format!("submit_prepared_artifact(relaxed) failed: {e}"))?;
    check_assert_eq!(
        classify_accepted_artifact(&submitted),
        PayloadTag::LegacyCompiledIr
    );
    let stored = journal
        .compiled_ir(submitted.digest)
        .map_err(|e| format!("compiled_ir read failed: {e}"))?;
    check_condition!(stored.is_some(), "artifact must be readable after submit");
    Ok(())
}

#[path = "acceptance_sequence_tests.rs"]
mod acceptance_sequence_tests;

#[path = "acceptance_sequence_failure_tests.rs"]
mod acceptance_sequence_failure_tests;

#[path = "acceptance_sequence_concurrency_tests.rs"]
mod acceptance_sequence_concurrency_tests;

fn wire_digest(bytes: &[u8]) -> vb_core::WorkflowDigest {
    vb_core::WorkflowDigest::from_bytes(blake3::hash(bytes).into())
}

proptest::proptest! {
    #[test]
    fn slice_d_artifact_wire(sequence: u64, ir in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..300),
        outer: [u8;32], inner: [u8;32]) {
        use vb_core::{RuntimePolicy, WorkflowDigest};
        let workflow = minimal_workflow().map_err(proptest::test_runner::TestCaseError::fail)?;
        let mut a = prepare_compiled_artifact(&workflow, RuntimePolicy::Strict, &[])?;
        a.ir = ir;
        a.accepted_at_seq = EventSeq::new(sequence);
        a.digest = WorkflowDigest::from_bytes(outer);
        a.verification.digest = WorkflowDigest::from_bytes(inner);
        // Postcard tuples are field concatenations. Neither recursive digest contributes bytes.
        let p = &a.verification;
        let proof = ([0u8;32], p.gate_count, p.durable, p.bounded_claimed, p.taint_safe_claimed,
            p.retry_safe_claimed, p.idempotency_verified_claimed, p.replayable_claimed,
            &p.idempotency_keyed, &p.idempotency_attested, &p.warnings, &p.evidence);
        let wire = postcard::to_allocvec(&([0u8;32], a.source_digest, a.policy_digest, &a.ir, proof,
            a.accepted_at_seq, &a.required_capabilities, &a.action_contracts, a.artifact_version))?;
        proptest::prop_assert_eq!(accepted_artifact_digest(&a)?, wire_digest(&wire));
    }

    #[test]
    fn slice_d_policy_bytes(limit in 1024..=1_000_000u32, relaxed: bool) {
        use vb_core::{CompiledWorkflow, RuntimePolicy, WorkflowDigest, artifact::ArtifactEvidence};
        let mut parts = minimal_workflow().map_err(proptest::test_runner::TestCaseError::fail)?.to_parts();
        parts.resource_contract.max_input_bytes = limit;
        parts.digest = WorkflowDigest::from_bytes([0;32]);
        parts.digest = wire_digest(&postcard::to_allocvec(&parts)?);
        let expected = wire_digest(&postcard::to_allocvec(&parts.resource_contract)?);
        let workflow = CompiledWorkflow::try_from_parts(parts)?;
        proptest::prop_assert_eq!(compute_policy_digest(&workflow)?, expected);
        let policy = if relaxed { RuntimePolicy::Relaxed } else { RuntimePolicy::Strict };
        let artifact = prepare_compiled_artifact(&workflow, policy, &[])?;
        let ArtifactEvidence::Verified(evidence) = &artifact.verification.evidence else {
            return Err(proptest::test_runner::TestCaseError::fail("expected verified evidence"));
        };
        proptest::prop_assert_eq!(evidence.policy_digest, expected);
        proptest::prop_assert_eq!(evidence.workflow_digest, workflow.digest());
        proptest::prop_assert_eq!(evidence.payload_digest, wire_digest(&artifact.ir));
        proptest::prop_assert_eq!(evidence.action_contract_digest, wire_digest(&[0]));
        proptest::prop_assert_eq!(evidence.admission_policy, policy);
    }
}
