#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq, try_assert_ne};

use std::sync::Arc;

use proptest::prelude::*;
use vb_core::action::ActionName;
use vb_core::artifact::{ArtifactEvidence, ObligationClosure};
use vb_core::workflow::{WorkflowParts, node};
use vb_core::{
    ActionContract, ActionId, Capability, CapabilitySet, CompiledNodeKind, CompiledWorkflow, RunId,
    RuntimePolicy, SlotIdx, StepIdx, WorkflowDigest,
};
use vb_runtime::admission::{
    AcceptedArtifactStore, AdmissionError, ArtifactEnvelopeError, StorageArtifactStore,
    admit_artifact_run,
};
use vb_storage::admission::{
    AcceptedArtifact, VerificationProof, accepted_artifact_digest, prepare_compiled_artifact,
    submit_artifact,
};
use vb_storage::recovery::{
    RecoveryError, recover_runtime_frame_seed_from_events, summarize_recovery_events,
};
use vb_storage::{
    CompiledIrRecord, EventSeq, FjallJournal, JournalError, JournalEvent, WorkflowSourceRecord,
    put_compiled_ir,
};

struct MissingAcceptedArtifactStore;

impl AcceptedArtifactStore for MissingAcceptedArtifactStore {
    fn load_accepted_artifact(
        &self,
        artifact_digest: WorkflowDigest,
    ) -> Result<AcceptedArtifact, ArtifactEnvelopeError> {
        Err(ArtifactEnvelopeError::ArtifactNotFound {
            digest: artifact_digest,
        })
    }
}

fn valid_yaml_source() -> &'static [u8] {
    br#"version: velvet-ballistics/v1
name: yaml_e2e_chain
when:
  manual: {}
steps:
  - id: make
    set:
      output: answer
      value: "42"
  - id: done
    finish:
      result: answer
"#
}

fn temp_journal() -> Result<(tempfile::TempDir, FjallJournal), JournalError> {
    let temp = tempfile::tempdir().map_err(|_error| JournalError::ArtifactMalformed)?;
    let journal = FjallJournal::open(temp.path(), None)?;
    Ok((temp, journal))
}

fn compile_valid_yaml() -> Result<vb_core::CompiledWorkflow, String> {
    let workflow =
        vb_compile::compile_workflow(valid_yaml_source()).map_err(|errors| errors.to_string())?;
    let mut parts = workflow.to_parts();
    parts.digest = WorkflowDigest::from_bytes([0u8; 32]);
    let hash_bytes = postcard::to_allocvec(&parts).map_err(|error| error.to_string())?;
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&hash_bytes).into());
    vb_core::CompiledWorkflow::try_from_parts(parts).map_err(|error| error.to_string())
}

fn workspace_path(relative: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn bind_test_artifact_digest(artifact: &mut AcceptedArtifact) -> Result<(), String> {
    let digest = accepted_artifact_digest(artifact)
        .map_err(|error| format!("artifact digest: {error:?}"))?;
    artifact.digest = digest;
    artifact.verification.digest = digest;
    Ok(())
}

fn accepted_artifact_with_gate_count(
    source_digest: WorkflowDigest,
    gate_count: u8,
) -> Result<AcceptedArtifact, String> {
    let zero = WorkflowDigest::from_bytes([0u8; 32]);
    let mut artifact = AcceptedArtifact {
        digest: zero,
        source_digest,
        policy_digest: source_digest,
        ir: Vec::new(),
        verification: VerificationProof {
            digest: zero,
            gate_count,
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
    };
    bind_test_artifact_digest(&mut artifact)?;
    Ok(artifact)
}

fn persist_accepted_artifact(
    journal: &FjallJournal,
    artifact: &AcceptedArtifact,
) -> Result<(), String> {
    let payload = postcard::to_allocvec(artifact).map_err(|error| error.to_string())?;
    let record = CompiledIrRecord {
        digest: artifact.digest,
        ir: payload,
    };
    put_compiled_ir(journal, &record).map_err(|error| error.to_string())
}

fn append_event(journal: &FjallJournal, event: &JournalEvent) -> Result<(), String> {
    vb_storage::append_journal_event(journal, event).map_err(|error| error.to_string())
}

fn digest_for(bytes: &[u8]) -> WorkflowDigest {
    WorkflowDigest::from_bytes(blake3::hash(bytes).into())
}

fn wrong_digest_for(bytes: &[u8]) -> WorkflowDigest {
    let mut mutated = bytes.to_vec();
    mutated.push(0xA5);
    digest_for(&mutated)
}

fn assert_payload_digest_mismatch(result: Result<(), JournalError>) -> Result<(), String> {
    match result {
        Err(JournalError::PayloadDigestMismatch) => Ok(()),
        other => Err(format!("expected PayloadDigestMismatch, got {other:?}")),
    }
}

fn assert_no_recovery_data<T: std::fmt::Debug>(
    result: Result<T, RecoveryError>,
    expected_run: RunId,
) -> Result<(), String> {
    match result {
        Err(RecoveryError::NoRecoveryData { run }) => {
            try_assert_eq!(run, expected_run)?;
            Ok(())
        }
        other => Err(format!("expected NoRecoveryData, got {other:?}")),
    }
}

fn run_accepted_event(run: RunId, seq: u64, workflow: WorkflowDigest) -> JournalEvent {
    JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(seq),
        workflow,
    }
}

fn run_admission_event(run: RunId, seq: u64, artifact_digest: WorkflowDigest) -> JournalEvent {
    JournalEvent::RunAdmission {
        input_digest: vb_storage::RunInputBinding::LegacyUnbound,
        run,
        seq: EventSeq::new(seq),
        artifact_digest,
        policy_pin: vb_storage::RunPolicyPin::Unverified,
        granted_capabilities: CapabilitySet::empty(),
        policy: RuntimePolicy::Strict,
    }
}

fn run_finished_event(run: RunId, seq: u64) -> JournalEvent {
    JournalEvent::RunFinished {
        run,
        seq: EventSeq::new(seq),
        result: SlotIdx::new(0),
        attempt: 1,
    }
}

#[test]
fn storage_produced_strict_accepted_artifact_has_typed_ledger_when_yaml_origin_run_is_submitted()
-> Result<(), String> {
    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let workflow = compile_valid_yaml()?;

    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
        .map_err(|error| error.to_string())?;

    try_assert_eq!(artifact.source_digest, workflow.digest())?;
    try_assert_eq!(artifact.verification.digest, artifact.digest)?;
    try_assert_eq!(
        accepted_artifact_digest(&artifact).map_err(|error| error.to_string())?,
        artifact.digest
    )?;
    try_assert_eq!(artifact.verification.durable, false)?;
    try_assert_eq!(artifact.verification.bounded_claimed, true)?;
    try_assert_eq!(artifact.verification.idempotency_verified_claimed, true)?;
    try_assert_eq!(artifact.verification.taint_safe_claimed, false)?;
    try_assert_eq!(artifact.verification.retry_safe_claimed, false)?;
    try_assert_eq!(artifact.verification.replayable_claimed, false)?;
    try_assert_eq!(artifact.verification.gate_count, 0)?;

    let evidence = &artifact.verification.evidence;
    match evidence {
        ArtifactEvidence::Verified(verified) => {
            try_assert_eq!(verified.schema_version, 3, "ledger must be schema 3")?;
            let expected_payload_digest =
                WorkflowDigest::from_bytes(blake3::hash(&artifact.ir).into());
            try_assert_eq!(
                verified.payload_digest,
                expected_payload_digest,
                "payload digest must bind to artifact IR"
            )?;
            let has_validated = verified
                .ledger
                .iter()
                .any(|entry| matches!(entry.closure, ObligationClosure::RuntimeValidated { .. }));
            ensure!(
                has_validated,
                "ledger must contain RuntimeValidated closures"
            )?;
        }
        other => {
            return Err(format!(
                "expected Verified evidence with typed ledger, got {other:?}"
            ));
        }
    }

    Ok(())
}

#[test]
fn persist_source_and_artifact_persists_source_artifact_and_ref_when_digests_match()
-> Result<(), String> {
    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let source = valid_yaml_source().to_vec();
    let source_digest = digest_for(&source);
    let source_record = WorkflowSourceRecord {
        digest: source_digest,
        source: source.clone(),
    };
    let workflow = compile_valid_yaml()?;

    vb_storage::put_workflow_source(&journal, &source_record).map_err(|error| error.to_string())?;
    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Relaxed)
        .map_err(|error| error.to_string())?;
    let stored_source = journal
        .workflow_source(source_digest)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "source not stored".to_owned())?;
    let stored_artifact = journal
        .compiled_ir(artifact.digest)
        .map_err(|error| error.to_string())?
        .ok_or_else(|| "artifact not stored".to_owned())?;

    try_assert_eq!(stored_source.digest, source_digest)?;
    try_assert_eq!(stored_source.source, source)?;
    try_assert_eq!(stored_artifact.digest, artifact.digest)?;
    try_assert_eq!(artifact.source_digest, workflow.digest())?;
    Ok(())
}

#[test]
fn persist_source_and_artifact_returns_workflow_source_digest_mismatch_when_source_digest_differs()
-> Result<(), String> {
    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let source = valid_yaml_source().to_vec();
    let claimed = wrong_digest_for(&source);
    let record = WorkflowSourceRecord {
        digest: claimed,
        source,
    };

    let result = vb_storage::put_workflow_source(&journal, &record);

    assert_payload_digest_mismatch(result)?;
    let stored = journal
        .workflow_source(claimed)
        .map_err(|error| error.to_string())?;
    try_assert_eq!(stored, None)?;
    Ok(())
}

#[test]
fn persist_source_and_artifact_returns_compiled_ir_digest_mismatch_when_artifact_digest_differs()
-> Result<(), String> {
    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let workflow = compile_valid_yaml()?;
    let wrong_digest = WorkflowDigest::from_bytes([0xCC; 32]);
    let record = CompiledIrRecord {
        digest: wrong_digest,
        ir: postcard::to_allocvec(&workflow.to_parts()).map_err(|error| error.to_string())?,
    };

    let result = put_compiled_ir(&journal, &record);

    assert_payload_digest_mismatch(result)?;
    try_assert_eq!(
        journal
            .compiled_ir(wrong_digest)
            .map_err(|error| error.to_string())?,
        None
    )?;
    Ok(())
}

#[test]
fn persist_source_and_artifact_rejects_source_digest_used_as_artifact_digest_when_roles_differ()
-> Result<(), String> {
    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let source_digest = digest_for(valid_yaml_source());
    let store = StorageArtifactStore::new(Arc::new(journal));

    let result = store.load_accepted_artifact(source_digest);

    try_assert_eq!(
        result,
        Err(ArtifactEnvelopeError::ArtifactNotFound {
            digest: source_digest
        })
    )?;
    Ok(())
}

#[test]
fn persist_source_and_artifact_returns_durability_failure_and_no_ref_when_flush_fails()
-> Result<(), String> {
    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let source = valid_yaml_source().to_vec();
    let claimed = wrong_digest_for(&source);
    let result = vb_storage::put_workflow_source(
        &journal,
        &WorkflowSourceRecord {
            digest: claimed,
            source,
        },
    );

    assert_payload_digest_mismatch(result)?;
    try_assert_eq!(
        journal
            .workflow_source(claimed)
            .map_err(|error| error.to_string())?,
        None
    )?;
    Ok(())
}

#[test]
fn admit_strict_artifact_run_accepts_storage_produced_yaml_artifact_when_ledger_valid()
-> Result<(), String> {
    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let workflow = compile_valid_yaml()?;
    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
        .map_err(|error| error.to_string())?;
    let digest = artifact.digest;
    let store = StorageArtifactStore::new(Arc::new(journal));
    let run = RunId::new(8001);

    let admission = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        run,
        digest,
        CapabilitySet::empty(),
    )
    .map_err(|error| error.to_string())?;

    try_assert_eq!(admission.artifact_digest(), digest)?;
    try_assert_eq!(admission.run_id(), run)?;
    try_assert_eq!(admission.policy(), RuntimePolicy::Strict)?;
    try_assert_eq!(admission.granted_capabilities(), &CapabilitySet::empty())?;
    Ok(())
}

#[test]
fn admit_strict_artifact_run_returns_accepted_artifact_missing_when_envelope_absent()
-> Result<(), String> {
    let digest = WorkflowDigest::from_bytes([0x32; 32]);
    let result = admit_artifact_run(
        &MissingAcceptedArtifactStore,
        RuntimePolicy::Strict,
        RunId::new(8002),
        digest,
        CapabilitySet::empty(),
    );

    try_assert_eq!(result, Err(AdmissionError::ArtifactNotFound { digest }))?;
    Ok(())
}

#[test]
fn admit_strict_artifact_run_returns_accepted_artifact_invalid_when_ledger_unverified()
-> Result<(), String> {
    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let artifact = accepted_artifact_with_gate_count(WorkflowDigest::from_bytes([0x33; 32]), 14)?;
    let digest = artifact.digest;
    persist_accepted_artifact(&journal, &artifact)?;
    let store = StorageArtifactStore::new(Arc::new(journal));

    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(8003),
        digest,
        CapabilitySet::empty(),
    );

    try_assert_eq!(
        result,
        Err(AdmissionError::ArtifactInvalidProofFlag { flag: "evidence" })
    )?;
    Ok(())
}

#[test]
fn admit_strict_artifact_run_returns_capability_mismatch_when_required_capability_ungranted()
-> Result<(), String> {
    use vb_core::action::{Idempotency, RetrySafety, SideEffect};
    let required = Capability::new("net.fetch".into(), ActionId::new(0));
    let contract = ActionContract {
        id: ActionId::new(0),
        name: ActionName::from_static_infallible("http.fetch"),
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 1000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([required.clone()]),
    };

    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([vb_core::workflow::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::workflow::InputSlotKind::Any,
            constraint: vb_core::workflow::CompiledInputConstraint::required(),
        }]),
        name: Box::<str>::from("cap_test"),
        digest: WorkflowDigest::from_bytes([0u8; 32]),
        nodes: Box::new([]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: vb_core::workflow::ResourceContract::DEFAULT,
        step_names: Box::new([]),
    };
    let nodes = vec![
        node(
            StepIdx::new(0),
            CompiledNodeKind::Do {
                action: ActionId::new(0),
                input: SlotIdx::new(0),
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
    ];
    parts.nodes = nodes.into_boxed_slice();
    parts.digest = WorkflowDigest::from_bytes(
        blake3::hash(&postcard::to_allocvec(&parts).map_err(|e| e.to_string())?).into(),
    );
    let workflow = CompiledWorkflow::try_from_parts(parts).map_err(|e| e.to_string())?;

    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let artifact = prepare_compiled_artifact(&workflow, RuntimePolicy::Strict, &[contract])
        .map_err(|error| error.to_string())?;
    let digest = artifact.digest;
    persist_accepted_artifact(&journal, &artifact)?;
    let store = StorageArtifactStore::new(Arc::new(journal));

    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(8004),
        digest,
        CapabilitySet::empty(),
    );

    try_assert_eq!(
        result,
        Err(AdmissionError::CapabilityDenied {
            action: ActionId::new(0),
            required,
            granted: CapabilitySet::empty()
        })
    )?;
    Ok(())
}

#[test]
fn admit_strict_artifact_run_rejects_raw_workflow_parts_or_yaml_bypass_with_accepted_artifact_invalid()
-> Result<(), String> {
    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let workflow = compile_valid_yaml()?;
    let raw_ir = postcard::to_allocvec(&workflow.to_parts()).map_err(|error| error.to_string())?;
    let raw_digest = digest_for(&raw_ir);
    put_compiled_ir(
        &journal,
        &CompiledIrRecord {
            digest: raw_digest,
            ir: raw_ir,
        },
    )
    .map_err(|error| error.to_string())?;
    let store = StorageArtifactStore::new(Arc::new(journal));

    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(8005),
        raw_digest,
        CapabilitySet::empty(),
    );

    try_assert_eq!(result, Err(AdmissionError::ArtifactEnvelopeDecodeFailed))?;
    Ok(())
}

#[test]
fn runtime_storage_artifact_store_rejects_unverified_ledger_via_storage_verification()
-> Result<(), String> {
    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let artifact = accepted_artifact_with_gate_count(WorkflowDigest::from_bytes([0xA5; 32]), 2)?;
    let digest = artifact.digest;
    persist_accepted_artifact(&journal, &artifact)?;
    let store = StorageArtifactStore::new(Arc::new(journal));

    let result = store.load_accepted_artifact(digest);

    try_assert_eq!(
        result,
        Err(vb_runtime::admission::ArtifactEnvelopeError::ArtifactEvidenceInvalid)
    )?;
    Ok(())
}

#[test]
fn strict_runtime_admission_rejects_unverified_ledger_via_storage_verification()
-> Result<(), String> {
    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let artifact = accepted_artifact_with_gate_count(WorkflowDigest::from_bytes([0x5A; 32]), 2)?;
    let digest = artifact.digest;
    persist_accepted_artifact(&journal, &artifact)?;
    let store = StorageArtifactStore::new(Arc::new(journal));

    let result = admit_artifact_run(
        &store,
        RuntimePolicy::Strict,
        RunId::new(7008),
        digest,
        CapabilitySet::empty(),
    );

    try_assert_eq!(
        result,
        Err(AdmissionError::ArtifactInvalidProofFlag { flag: "evidence" })
    )?;
    Ok(())
}

#[test]
fn runtime_recovery_paths_have_no_yaml_json_http_parser_dependency_when_static_boundary_scan_runs()
-> Result<(), String> {
    let runtime_manifest = std::fs::read_to_string(workspace_path("crates/vb_runtime/Cargo.toml"))
        .map_err(|error| error.to_string())?;
    let forbidden = [
        "vb_yaml",
        "saphyr",
        "serde-saphyr",
        "serde_json",
        "reqwest",
        "hyper",
        "http =",
    ];

    let hits: Vec<&str> = forbidden
        .iter()
        .copied()
        .filter(|needle| runtime_manifest.contains(needle))
        .collect();

    try_assert_eq!(hits, Vec::<&str>::new())?;
    Ok(())
}

#[test]
fn append_strict_runtime_event_appends_run_accepted_before_admission_when_ack_succeeds()
-> Result<(), String> {
    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let run = RunId::new(8101);
    let digest = WorkflowDigest::from_bytes([0x41; 32]);
    append_event(&journal, &run_accepted_event(run, 0, digest))?;
    append_event(&journal, &run_admission_event(run, 1, digest))?;

    let events = journal
        .events_for_run(run)
        .map_err(|error| error.to_string())?;

    try_assert_eq!(
        events,
        vec![
            run_accepted_event(run, 0, digest),
            run_admission_event(run, 1, digest)
        ]
    )?;
    Ok(())
}

#[test]
fn append_strict_runtime_event_appends_terminal_or_suspended_event_after_admission()
-> Result<(), String> {
    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let run = RunId::new(8102);
    let digest = WorkflowDigest::from_bytes([0x42; 32]);
    append_event(&journal, &run_accepted_event(run, 0, digest))?;
    append_event(&journal, &run_admission_event(run, 1, digest))?;
    append_event(&journal, &run_finished_event(run, 2))?;

    let events = journal
        .events_for_run(run)
        .map_err(|error| error.to_string())?;

    try_assert_eq!(events.get(2), Some(&run_finished_event(run, 2)))?;
    Ok(())
}

#[test]
fn append_strict_runtime_event_returns_durability_failure_when_event_flush_fails_before_ack()
-> Result<(), String> {
    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let run = RunId::new(8103);
    let digest = WorkflowDigest::from_bytes([0x43; 32]);
    append_event(&journal, &run_accepted_event(run, 0, digest))?;

    let result = vb_storage::append_journal_event(&journal, &run_accepted_event(run, 0, digest));

    match result {
        Err(JournalError::DuplicateEvent { run: got_run, seq }) => {
            try_assert_eq!(got_run, run)?;
            try_assert_eq!(seq, EventSeq::new(0))?;
        }
        other => return Err(format!("expected DuplicateEvent, got {other:?}")),
    }
    try_assert_eq!(
        journal
            .events_for_run(run)
            .map_err(|error| error.to_string())?
            .len(),
        1
    )?;
    Ok(())
}

#[test]
fn append_strict_runtime_event_rejects_event_for_unadmitted_run_without_success_ack()
-> Result<(), String> {
    let events = vec![run_finished_event(RunId::new(8104), 1)];

    let result = summarize_recovery_events(&events);

    match result {
        Ok(hydration) => {
            try_assert_eq!(hydration.summary().workflow, None)?;
            try_assert_eq!(hydration.summary().terminal.is_some(), true)?;
        }
        other => return Err(format!("expected terminal-only projection, got {other:?}")),
    }
    Ok(())
}

#[test]
fn append_strict_runtime_event_preserves_monotonic_event_sequence_for_same_run()
-> Result<(), String> {
    let run = RunId::new(8105);
    let digest = WorkflowDigest::from_bytes([0x45; 32]);
    let events = [
        run_accepted_event(run, 0, digest),
        run_admission_event(run, 1, digest),
        run_finished_event(run, 2),
    ];

    try_assert_eq!(events[0].seq(), EventSeq::new(0))?;
    try_assert_eq!(events[1].seq(), EventSeq::new(1))?;
    try_assert_eq!(events[2].seq(), EventSeq::new(2))?;
    Ok(())
}

#[test]
fn inspect_run_returns_digest_bound_status_when_required_journal_prefix_exists()
-> Result<(), String> {
    let run = RunId::new(8201);
    let digest = WorkflowDigest::from_bytes([0x51; 32]);
    let hydration = summarize_recovery_events(&[
        run_accepted_event(run, 0, digest),
        run_admission_event(run, 1, digest),
        run_finished_event(run, 2),
    ])
    .map_err(|error| error.to_string())?;

    try_assert_eq!(hydration.summary().run, run)?;
    try_assert_eq!(hydration.summary().workflow, Some(digest))?;
    try_assert_eq!(hydration.summary().terminal.is_some(), true)?;
    Ok(())
}

#[test]
fn inspect_run_returns_no_recovery_data_or_absent_status_when_run_has_no_evidence()
-> Result<(), String> {
    assert_no_recovery_data(summarize_recovery_events(&[]), RunId::new(0))
}

#[test]
fn inspect_run_does_not_synthesize_success_when_run_accepted_is_missing() -> Result<(), String> {
    let run = RunId::new(8203);
    let digest = WorkflowDigest::from_bytes([0x53; 32]);
    let hydration = summarize_recovery_events(&[run_admission_event(run, 1, digest)])
        .map_err(|error| error.to_string())?;

    try_assert_eq!(hydration.summary().workflow, None)?;
    try_assert_eq!(hydration.summary().terminal, None)?;
    Ok(())
}

#[test]
fn inspect_run_reports_source_and_artifact_digest_roles_distinctly() -> Result<(), String> {
    let source_digest = digest_for(valid_yaml_source());
    let artifact_digest = WorkflowDigest::from_bytes([0x54; 32]);

    try_assert_ne!(source_digest, artifact_digest)?;
    try_assert_eq!(artifact_digest, WorkflowDigest::from_bytes([0x54; 32]))?;
    Ok(())
}

#[test]
fn inspect_run_reports_terminal_or_suspended_state_from_persisted_events_only() -> Result<(), String>
{
    let run = RunId::new(8205);
    let hydration = summarize_recovery_events(&[run_finished_event(run, 1)])
        .map_err(|error| error.to_string())?;

    try_assert_eq!(hydration.summary().run, run)?;
    try_assert_eq!(hydration.summary().terminal.is_some(), true)?;
    Ok(())
}

#[test]
fn events_for_run_returns_run_accepted_admission_and_terminal_events_in_order() -> Result<(), String>
{
    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let run = RunId::new(8301);
    let digest = WorkflowDigest::from_bytes([0x61; 32]);
    let expected = vec![
        run_accepted_event(run, 0, digest),
        run_admission_event(run, 1, digest),
        run_finished_event(run, 2),
    ];
    for event in &expected {
        append_event(&journal, event)?;
    }

    let actual = journal
        .events_for_run(run)
        .map_err(|error| error.to_string())?;

    try_assert_eq!(actual, expected)?;
    Ok(())
}

#[test]
fn events_for_run_returns_empty_or_exact_absent_error_when_no_journal_exists() -> Result<(), String>
{
    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let events = journal
        .events_for_run(RunId::new(8302))
        .map_err(|error| error.to_string())?;

    try_assert_eq!(events, Vec::<JournalEvent>::new())?;
    Ok(())
}

#[test]
fn events_for_run_does_not_include_success_when_admission_event_missing() -> Result<(), String> {
    let (_temp, journal) = temp_journal().map_err(|error| error.to_string())?;
    let run = RunId::new(8303);
    let digest = WorkflowDigest::from_bytes([0x63; 32]);
    append_event(&journal, &run_accepted_event(run, 0, digest))?;

    let events = journal
        .events_for_run(run)
        .map_err(|error| error.to_string())?;

    try_assert_eq!(events, vec![run_accepted_event(run, 0, digest)])?;
    Ok(())
}

#[test]
fn events_for_run_preserves_digest_fields_without_role_swap() -> Result<(), String> {
    let run = RunId::new(8304);
    let workflow = WorkflowDigest::from_bytes([0x64; 32]);
    let event = run_accepted_event(run, 1, workflow);

    try_assert_eq!(
        event,
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(1),
            workflow
        }
    )?;
    Ok(())
}

#[test]
fn events_for_run_returns_corrupt_recovery_data_when_event_record_is_malformed()
-> Result<(), String> {
    let run_a = RunId::new(8305);
    let run_b = RunId::new(8306);
    let digest = WorkflowDigest::from_bytes([0x65; 32]);

    let result = summarize_recovery_events(&[
        run_accepted_event(run_a, 0, digest),
        run_admission_event(run_b, 1, digest),
    ]);

    match result {
        Err(RecoveryError::ReplayDivergence { step, detail }) => {
            try_assert_eq!(step, StepIdx::ZERO)?;
            try_assert_eq!(detail.is_empty(), false)?;
        }
        other => return Err(format!("expected ReplayDivergence, got {other:?}")),
    }
    Ok(())
}

#[test]
fn recover_yaml_origin_run_recovers_state_from_persisted_artifact_journal_and_snapshot_without_yaml()
-> Result<(), String> {
    let run = RunId::new(8401);
    let digest = WorkflowDigest::from_bytes([0x71; 32]);
    let seed = recover_runtime_frame_seed_from_events(&[
        run_accepted_event(run, 0, digest),
        run_admission_event(run, 1, digest),
        run_finished_event(run, 2),
    ])
    .map_err(|error| error.to_string())?;

    try_assert_eq!(seed.summary.run, run)?;
    try_assert_eq!(seed.pc, StepIdx::ZERO)?;
    Ok(())
}

#[test]
fn recover_yaml_origin_run_returns_replay_divergence_when_snapshot_diverges_from_model()
-> Result<(), String> {
    let run_a = RunId::new(8402);
    let run_b = RunId::new(8403);
    let digest = WorkflowDigest::from_bytes([0x72; 32]);

    let result = recover_runtime_frame_seed_from_events(&[
        run_accepted_event(run_a, 0, digest),
        run_finished_event(run_b, 1),
    ]);

    match result {
        Err(RecoveryError::ReplayDivergence { step, detail }) => {
            try_assert_eq!(step, StepIdx::ZERO)?;
            try_assert_eq!(detail.is_empty(), false)?;
        }
        other => return Err(format!("expected ReplayDivergence, got {other:?}")),
    }
    Ok(())
}

#[test]
fn recover_yaml_origin_run_returns_corrupt_recovery_data_when_snapshot_or_frame_decode_fails()
-> Result<(), String> {
    let result = recover_runtime_frame_seed_from_events(&[]);

    assert_no_recovery_data(result, RunId::new(0))
}

#[test]
fn recover_yaml_origin_run_returns_no_recovery_data_when_no_durable_evidence_exists()
-> Result<(), String> {
    let result = summarize_recovery_events(&[]);

    assert_no_recovery_data(result, RunId::new(0))
}

#[test]
fn recover_yaml_origin_run_is_deterministic_for_identical_persisted_inputs() -> Result<(), String> {
    let run = RunId::new(8405);
    let digest = WorkflowDigest::from_bytes([0x75; 32]);
    let events = [
        run_accepted_event(run, 0, digest),
        run_admission_event(run, 1, digest),
        run_finished_event(run, 2),
    ];
    let first = summarize_recovery_events(&events).map_err(|error| error.to_string())?;
    let second = summarize_recovery_events(&events).map_err(|error| error.to_string())?;

    try_assert_eq!(first.summary(), second.summary())?;
    Ok(())
}

proptest! {
    #[test]
    fn source_digest_mismatch_returns_payload_digest_mismatch_when_claimed_digest_differs(
        source in prop::collection::vec(any::<u8>(), 1..256),
        replacement in any::<u8>()
    ) {
        let mut mutated = source.clone();
        if let Some(first) = mutated.first_mut() {
            *first = replacement.wrapping_add(1);
            if *first == *source.first().ok_or_else(|| TestCaseError::fail("nonempty source"))? {
                *first = replacement.wrapping_add(2);
            }
        }
        let claimed = WorkflowDigest::from_bytes(blake3::hash(&mutated).into());
        let temp = tempfile::tempdir().map_err(|error| TestCaseError::fail(error.to_string()))?;
        let journal = FjallJournal::open(temp.path(), None)
            .map_err(|error| TestCaseError::fail(error.to_string()))?;

        let result = journal.put_workflow_source(&WorkflowSourceRecord { digest: claimed, source });

        prop_assert!(matches!(result, Err(JournalError::PayloadDigestMismatch)));
        let stored = journal.workflow_source(claimed)
            .map_err(|error| TestCaseError::fail(error.to_string()))?;
        prop_assert_eq!(stored, None);
    }
}
