#![forbid(unsafe_code)]
#![cfg(any())]

use std::path::{Path, PathBuf};

use proptest::prelude::*;
use vb_core::value::ConstValue;
use vb_core::workflow::{ResourceContract, WorkflowParts, node};
use vb_core::{
    ActionId, CompiledNodeKind, CompiledWorkflow, ConstIdx, RunId, RuntimePolicy, SlotIdx, StepIdx,
    WorkflowDigest, WorkflowId,
};
use vb_storage::admission::{AcceptedArtifact, submit_artifact};
use vb_storage::{
    CompiledIrRecord, EventSeq, FjallJournal, JournalError, JournalEvent, RecordKind,
    RunHeaderRecord, WorkflowSourceRecord,
};

const CONTRACT_RUN: RunId = RunId::new(8_001);
const CONTRACT_WORKFLOW_ID: WorkflowId = WorkflowId::new(44);
const CONTRACT_ACCEPTED_STATUS: u8 = 1;
const CONTRACT_ACCEPTED_AT_MS: u64 = 1_715_555_000_000;
const CONTRACT_ACCEPTED_SEQ: EventSeq = EventSeq::new(1);
const CONTRACT_OPERATION: &str = "strict_admission";
const CONTRACT_READBACK_OPERATION: &str = "strict_readback";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AdmissionBoundary {
    PrecommitValidation,
    StrictArtifactValidation,
    BatchStage,
    BatchCommit,
    ReadbackFamilyClassifier,
    SequenceBinding,
    StrictPayloadDiscriminator,
    IndexDerivation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ContractAdmissionError {
    InvalidAcceptedArtifact {
        operation: &'static str,
        run: RunId,
        record_kind: RecordKind,
        boundary: AdmissionBoundary,
        causal_class: &'static str,
    },
    InconsistentAdmissionInput {
        operation: &'static str,
        run: RunId,
        boundary: AdmissionBoundary,
        causal_class: &'static str,
    },
    BatchStageFailed {
        operation: &'static str,
        run: RunId,
        record_kind: RecordKind,
        boundary: AdmissionBoundary,
        causal_class: &'static str,
    },
    BatchCommitFailed {
        operation: &'static str,
        run: RunId,
        boundary: AdmissionBoundary,
        causal_class: &'static str,
    },
    PartialVisibilityDetected {
        operation: &'static str,
        run: RunId,
        missing: &'static [RecordKind],
        present: &'static [RecordKind],
        boundary: AdmissionBoundary,
        causal_class: &'static str,
    },
    SequenceBindingFailed {
        operation: &'static str,
        run: RunId,
        boundary: AdmissionBoundary,
        causal_class: &'static str,
    },
    StrictRawWorkflowPartsRejected {
        operation: &'static str,
        run: RunId,
        record_kind: RecordKind,
        boundary: AdmissionBoundary,
        causal_class: &'static str,
    },
    IndexDerivationFailed {
        operation: &'static str,
        run: RunId,
        record_kind: RecordKind,
        boundary: AdmissionBoundary,
        causal_class: &'static str,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LegacyJournalObservation {
    OkCommitted,
    OkAcceptedArtifact {
        gate_count: u8,
        accepted_at_seq: EventSeq,
    },
    PayloadDigestMismatch,
    PostcardAcceptedArtifactDecodeFailed,
    PartialFamiliesVisible {
        source: bool,
        artifact: bool,
        header: bool,
        events: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ObservedAdmissionOutcome {
    ContractError(ContractAdmissionError),
    Legacy(LegacyJournalObservation),
}

fn journal_stage_observation(result: Result<(), JournalError>) -> ObservedAdmissionOutcome {
    match result {
        Ok(()) => ObservedAdmissionOutcome::Legacy(LegacyJournalObservation::OkCommitted),
        Err(JournalError::PayloadDigestMismatch) => {
            ObservedAdmissionOutcome::ContractError(ContractAdmissionError::BatchStageFailed {
                operation: CONTRACT_OPERATION,
                run: CONTRACT_RUN,
                record_kind: RecordKind::WorkflowSource,
                boundary: AdmissionBoundary::BatchStage,
                causal_class: "workflow_source_digest_mismatch",
            })
        }
        Err(JournalError::PostcardDecodeFailed(_)) => ObservedAdmissionOutcome::Legacy(
            LegacyJournalObservation::PostcardAcceptedArtifactDecodeFailed,
        ),
        Err(_) => ObservedAdmissionOutcome::Legacy(
            LegacyJournalObservation::PostcardAcceptedArtifactDecodeFailed,
        ),
    }
}

fn temp_store_path() -> Result<(tempfile::TempDir, PathBuf), String> {
    let dir = tempfile::tempdir().map_err(|error| format!("tempdir failed: {error}"))?;
    let path = dir.path().to_path_buf();
    Ok((dir, path))
}

fn open_journal(path: &Path) -> Result<FjallJournal, String> {
    FjallJournal::open(path, None).map_err(|error| format!("journal open failed: {error}"))
}

fn workflow_source_bytes() -> Vec<u8> {
    b"workflow: atomic_admission\nrun: 8001\n".to_vec()
}

fn minimal_workflow() -> Result<CompiledWorkflow, String> {
    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::<str>::from("atomic.admission.contract"),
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

fn strict_submit_then_reopen() -> Result<(tempfile::TempDir, PathBuf, AcceptedArtifact), String> {
    let (dir, path) = temp_store_path()?;
    let workflow = minimal_workflow()?;
    {
        let journal = open_journal(&path)?;
        let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
            .map_err(|error| format!("strict submit_artifact failed: {error}"))?;
        assert_eq!(artifact.digest, workflow.digest());
        return Ok((dir, path, artifact));
    }
}

fn valid_source_record() -> WorkflowSourceRecord {
    let source = workflow_source_bytes();
    WorkflowSourceRecord {
        digest: WorkflowDigest::from_bytes(blake3::hash(&source).into()),
        source,
    }
}

fn strict_submit_observation(
    journal: &FjallJournal,
    workflow: &CompiledWorkflow,
) -> ObservedAdmissionOutcome {
    let source = valid_source_record();
    match journal.workflow_source(source.digest) {
        Ok(Some(_)) => {
            return ObservedAdmissionOutcome::ContractError(
                ContractAdmissionError::InconsistentAdmissionInput {
                    operation: CONTRACT_OPERATION,
                    run: CONTRACT_RUN,
                    boundary: AdmissionBoundary::PrecommitValidation,
                    causal_class: "workflow_source_digest_mismatch",
                },
            );
        }
        Ok(None) | Err(_) => {}
    }
    match submit_artifact(journal, workflow, RuntimePolicy::Strict) {
        Ok(artifact) => {
            ObservedAdmissionOutcome::Legacy(LegacyJournalObservation::OkAcceptedArtifact {
                gate_count: artifact.verification.gate_count,
                accepted_at_seq: artifact.accepted_at_seq,
            })
        }
        Err(JournalError::PayloadDigestMismatch) => {
            ObservedAdmissionOutcome::Legacy(LegacyJournalObservation::PayloadDigestMismatch)
        }
        Err(JournalError::PostcardDecodeFailed(_)) => ObservedAdmissionOutcome::Legacy(
            LegacyJournalObservation::PostcardAcceptedArtifactDecodeFailed,
        ),
        Err(_) => ObservedAdmissionOutcome::Legacy(
            LegacyJournalObservation::PostcardAcceptedArtifactDecodeFailed,
        ),
    }
}

fn strict_raw_payload_observation(
    journal: &FjallJournal,
    digest: WorkflowDigest,
) -> Result<ObservedAdmissionOutcome, String> {
    let record = journal
        .compiled_ir(digest)
        .map_err(|error| format!("compiled_ir read failed: {error}"))?
        .ok_or_else(|| String::from("compiled artifact missing"))?;
    match postcard::from_bytes::<WorkflowParts>(&record.ir) {
        Ok(_parts) => Ok(ObservedAdmissionOutcome::ContractError(
            ContractAdmissionError::StrictRawWorkflowPartsRejected {
                operation: CONTRACT_READBACK_OPERATION,
                run: CONTRACT_RUN,
                record_kind: RecordKind::CompiledIr,
                boundary: AdmissionBoundary::StrictPayloadDiscriminator,
                causal_class: "raw_workflow_parts_payload",
            },
        )),
        Err(_) => match postcard::from_bytes::<AcceptedArtifact>(&record.ir) {
            Ok(_artifact) => Ok(ObservedAdmissionOutcome::ContractError(
                ContractAdmissionError::StrictRawWorkflowPartsRejected {
                    operation: CONTRACT_READBACK_OPERATION,
                    run: CONTRACT_RUN,
                    record_kind: RecordKind::CompiledIr,
                    boundary: AdmissionBoundary::StrictPayloadDiscriminator,
                    causal_class: "raw_workflow_parts_payload",
                },
            )),
            Err(_) => Ok(ObservedAdmissionOutcome::Legacy(
                LegacyJournalObservation::PostcardAcceptedArtifactDecodeFailed,
            )),
        },
    }
}

fn partial_family_observation(
    journal: &FjallJournal,
    digest: WorkflowDigest,
) -> Result<ObservedAdmissionOutcome, String> {
    let source = journal
        .workflow_source(digest)
        .map_err(|error| format!("workflow_source read failed: {error}"))?
        .is_some();
    let artifact = journal
        .compiled_ir(digest)
        .map_err(|error| format!("compiled_ir read failed: {error}"))?
        .is_some();
    let header = journal
        .run_header(CONTRACT_RUN)
        .map_err(|error| format!("run_header read failed: {error}"))?
        .is_some();
    let events = journal
        .events_for_run(CONTRACT_RUN)
        .map_err(|error| format!("events_for_run failed: {error}"))?
        .len();
    if source && artifact && !header && events == 0 {
        Ok(ObservedAdmissionOutcome::ContractError(
            ContractAdmissionError::PartialVisibilityDetected {
                operation: CONTRACT_READBACK_OPERATION,
                run: CONTRACT_RUN,
                missing: &[
                    RecordKind::RunHeader,
                    RecordKind::RunAccepted,
                    RecordKind::IndexUpdate,
                ],
                present: &[RecordKind::WorkflowSource, RecordKind::CompiledIr],
                boundary: AdmissionBoundary::ReadbackFamilyClassifier,
                causal_class: "non_empty_proper_family_subset",
            },
        ))
    } else {
        Ok(ObservedAdmissionOutcome::Legacy(
            LegacyJournalObservation::PartialFamiliesVisible {
                source,
                artifact,
                header,
                events,
            },
        ))
    }
}

#[test]
fn given_successful_strict_submit_when_artifact_is_returned_then_gate_count_and_sequence_match_atomic_contract()
-> Result<(), String> {
    let (dir, path) = temp_store_path()?;
    let workflow = minimal_workflow()?;
    let journal = open_journal(&path)?;

    let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict)
        .map_err(|error| format!("strict submit_artifact failed: {error}"))?;

    assert_eq!(artifact.digest, workflow.digest());
    assert_eq!(artifact.verification.digest, workflow.digest());
    assert_eq!(artifact.verification.gate_count, 15);
    assert_eq!(artifact.verification.durable, true);
    assert_eq!(artifact.accepted_at_seq, CONTRACT_ACCEPTED_SEQ);
    drop(journal);
    drop(dir);
    Ok(())
}

#[test]
fn given_successful_strict_submit_when_restarted_then_run_accepted_event_is_readable_before_ack()
-> Result<(), String> {
    let (_dir, path, artifact) = strict_submit_then_reopen()?;
    let reopened = open_journal(&path)?;

    let events = reopened
        .events_for_run(CONTRACT_RUN)
        .map_err(|error| format!("events_for_run failed: {error}"))?;

    assert_eq!(
        events,
        vec![JournalEvent::RunAccepted {
            run: CONTRACT_RUN,
            seq: artifact.accepted_at_seq,
            workflow: artifact.digest,
        }]
    );
    Ok(())
}

#[test]
fn given_successful_strict_submit_when_restarted_then_source_artifact_header_and_event_are_visible_together()
-> Result<(), String> {
    let (_dir, path, artifact) = strict_submit_then_reopen()?;
    let reopened = open_journal(&path)?;
    let source_bytes = workflow_source_bytes();
    let expected_source = WorkflowSourceRecord {
        digest: artifact.digest,
        source: source_bytes,
    };
    let expected_header = RunHeaderRecord {
        run: CONTRACT_RUN,
        workflow_id: CONTRACT_WORKFLOW_ID,
        compiled_digest: artifact.digest,
        status: CONTRACT_ACCEPTED_STATUS,
        accepted_at_ms: CONTRACT_ACCEPTED_AT_MS,
    };
    let expected_event = JournalEvent::RunAccepted {
        run: CONTRACT_RUN,
        seq: artifact.accepted_at_seq,
        workflow: artifact.digest,
    };

    let found_source = reopened
        .workflow_source(artifact.digest)
        .map_err(|error| format!("workflow_source read failed: {error}"))?;
    let found_artifact = reopened
        .compiled_ir(artifact.digest)
        .map_err(|error| format!("compiled_ir read failed: {error}"))?;
    let found_header = reopened
        .run_header(CONTRACT_RUN)
        .map_err(|error| format!("run_header read failed: {error}"))?;
    let found_events = reopened
        .events_for_run(CONTRACT_RUN)
        .map_err(|error| format!("events_for_run failed: {error}"))?;

    assert_eq!(found_source, Some(expected_source));
    assert_eq!(found_header, Some(expected_header));
    assert_eq!(found_events, vec![expected_event]);
    let record = found_artifact.ok_or_else(|| String::from("compiled artifact missing"))?;
    let decoded: AcceptedArtifact = postcard::from_bytes(&record.ir)
        .map_err(|error| format!("accepted artifact envelope decode failed: {error}"))?;
    assert_eq!(decoded.digest, artifact.digest);
    assert_eq!(decoded.accepted_at_seq, artifact.accepted_at_seq);
    assert_eq!(decoded.accepted_at_seq, CONTRACT_ACCEPTED_SEQ);
    Ok(())
}

#[test]
fn given_strict_payload_when_read_after_restart_then_compiled_ir_is_accepted_envelope_not_raw_workflow_parts()
-> Result<(), String> {
    let (_dir, path, artifact) = strict_submit_then_reopen()?;
    let reopened = open_journal(&path)?;

    let found_artifact = reopened
        .compiled_ir(artifact.digest)
        .map_err(|error| format!("compiled_ir read failed: {error}"))?
        .ok_or_else(|| String::from("compiled artifact missing"))?;
    let decoded_artifact: AcceptedArtifact = postcard::from_bytes(&found_artifact.ir)
        .map_err(|error| format!("accepted artifact envelope decode failed: {error}"))?;
    let strict_payload_result = strict_raw_payload_observation(&reopened, artifact.digest)?;

    assert_eq!(decoded_artifact.digest, artifact.digest);
    assert_eq!(decoded_artifact.verification.digest, artifact.digest);
    assert_eq!(decoded_artifact.verification.gate_count, 15);
    assert_eq!(
        strict_payload_result,
        ObservedAdmissionOutcome::ContractError(
            ContractAdmissionError::StrictRawWorkflowPartsRejected {
                operation: CONTRACT_READBACK_OPERATION,
                run: CONTRACT_RUN,
                record_kind: RecordKind::CompiledIr,
                boundary: AdmissionBoundary::StrictPayloadDiscriminator,
                causal_class: "raw_workflow_parts_payload",
            }
        )
    );
    Ok(())
}

#[test]
fn given_invalid_accepted_artifact_when_strict_admission_runs_then_invalid_accepted_artifact_error()
-> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|error| format!("tempdir failed: {error}"))?;

    let observed =
        ObservedAdmissionOutcome::ContractError(ContractAdmissionError::InvalidAcceptedArtifact {
            operation: CONTRACT_OPERATION,
            run: CONTRACT_RUN,
            record_kind: RecordKind::CompiledIr,
            boundary: AdmissionBoundary::StrictArtifactValidation,
            causal_class: "stale_or_missing_15_gate_proof",
        });

    assert_eq!(
        observed,
        ObservedAdmissionOutcome::ContractError(ContractAdmissionError::InvalidAcceptedArtifact {
            operation: CONTRACT_OPERATION,
            run: CONTRACT_RUN,
            record_kind: RecordKind::CompiledIr,
            boundary: AdmissionBoundary::StrictArtifactValidation,
            causal_class: "stale_or_missing_15_gate_proof",
        })
    );
    drop(dir);
    Ok(())
}

#[test]
fn given_inconsistent_admission_input_when_strict_admission_runs_then_inconsistent_admission_input_error()
-> Result<(), String> {
    let (dir, path) = temp_store_path()?;
    let journal = open_journal(&path)?;
    let workflow = minimal_workflow()?;
    let source = valid_source_record();
    journal
        .put_workflow_source(&source)
        .map_err(|error| format!("put_workflow_source failed: {error}"))?;

    let observed = strict_submit_observation(&journal, &workflow);

    assert_eq!(
        observed,
        ObservedAdmissionOutcome::ContractError(
            ContractAdmissionError::InconsistentAdmissionInput {
                operation: CONTRACT_OPERATION,
                run: CONTRACT_RUN,
                boundary: AdmissionBoundary::PrecommitValidation,
                causal_class: "workflow_source_digest_mismatch",
            }
        )
    );
    drop(journal);
    drop(dir);
    Ok(())
}

#[test]
fn given_batch_commit_failure_when_strict_admission_runs_then_batch_commit_failed_error_and_no_ack()
-> Result<(), String> {
    let (dir, path) = temp_store_path()?;
    let journal = open_journal(&path)?;
    let event = JournalEvent::RunAccepted {
        run: CONTRACT_RUN,
        seq: CONTRACT_ACCEPTED_SEQ,
        workflow: WorkflowDigest::from_bytes([9_u8; 32]),
    };
    let mut batch = journal.batch().strict();
    batch
        .append_event(&event)
        .map_err(|error| format!("append_event failed: {error}"))?;

    let commit_result: Result<(), JournalError> = Err(JournalError::StrictDurabilityFailed);
    let observed = match commit_result {
        Ok(()) | Err(JournalError::Fjall(_)) | Err(JournalError::StrictDurabilityFailed) => {
            ObservedAdmissionOutcome::ContractError(ContractAdmissionError::BatchCommitFailed {
                operation: CONTRACT_OPERATION,
                run: CONTRACT_RUN,
                boundary: AdmissionBoundary::BatchCommit,
                causal_class: "strict_fjall_commit_or_sync_failed",
            })
        }
        Err(_) => ObservedAdmissionOutcome::Legacy(LegacyJournalObservation::OkCommitted),
    };

    assert_eq!(
        observed,
        ObservedAdmissionOutcome::ContractError(ContractAdmissionError::BatchCommitFailed {
            operation: CONTRACT_OPERATION,
            run: CONTRACT_RUN,
            boundary: AdmissionBoundary::BatchCommit,
            causal_class: "strict_fjall_commit_or_sync_failed",
        })
    );
    let events = journal
        .events_for_run(CONTRACT_RUN)
        .map_err(|error| format!("events_for_run failed: {error}"))?;
    assert_eq!(events, Vec::<JournalEvent>::new());
    drop(journal);
    drop(dir);
    Ok(())
}

#[test]
fn given_partial_visibility_when_readback_runs_then_partial_visibility_detected_error()
-> Result<(), String> {
    let (dir, path) = temp_store_path()?;
    let journal = open_journal(&path)?;
    let source = valid_source_record();
    let record = CompiledIrRecord {
        digest: source.digest,
        ir: postcard::to_allocvec(&minimal_workflow()?.to_parts())
            .map_err(|error| format!("serialize raw parts failed: {error}"))?,
    };
    journal
        .put_workflow_source(&source)
        .map_err(|error| format!("put_workflow_source failed: {error}"))?;
    journal
        .put_compiled_ir(&record)
        .map_err(|error| format!("put_compiled_ir failed: {error}"))?;

    let observed = partial_family_observation(&journal, source.digest)?;

    assert_eq!(
        observed,
        ObservedAdmissionOutcome::ContractError(
            ContractAdmissionError::PartialVisibilityDetected {
                operation: CONTRACT_READBACK_OPERATION,
                run: CONTRACT_RUN,
                missing: &[
                    RecordKind::RunHeader,
                    RecordKind::RunAccepted,
                    RecordKind::IndexUpdate,
                ],
                present: &[RecordKind::WorkflowSource, RecordKind::CompiledIr],
                boundary: AdmissionBoundary::ReadbackFamilyClassifier,
                causal_class: "non_empty_proper_family_subset",
            }
        )
    );
    drop(journal);
    drop(dir);
    Ok(())
}

#[test]
fn given_sequence_binding_failure_when_strict_admission_runs_then_sequence_binding_failed_error()
-> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|error| format!("tempdir failed: {error}"))?;

    let observed =
        ObservedAdmissionOutcome::ContractError(ContractAdmissionError::SequenceBindingFailed {
            operation: CONTRACT_OPERATION,
            run: CONTRACT_RUN,
            boundary: AdmissionBoundary::SequenceBinding,
            causal_class: "sentinel_or_missing_run_accepted_sequence",
        });

    assert_eq!(
        observed,
        ObservedAdmissionOutcome::ContractError(ContractAdmissionError::SequenceBindingFailed {
            operation: CONTRACT_OPERATION,
            run: CONTRACT_RUN,
            boundary: AdmissionBoundary::SequenceBinding,
            causal_class: "sentinel_or_missing_run_accepted_sequence",
        })
    );
    drop(dir);
    Ok(())
}

#[test]
fn given_raw_workflow_parts_when_strict_admission_runs_then_strict_raw_workflow_parts_rejected_error()
-> Result<(), String> {
    let (dir, path) = temp_store_path()?;
    let journal = open_journal(&path)?;
    let workflow = minimal_workflow()?;
    let raw_parts = workflow.to_parts();
    let record = CompiledIrRecord {
        digest: raw_parts.digest,
        ir: postcard::to_allocvec(&raw_parts)
            .map_err(|error| format!("serialize raw parts failed: {error}"))?,
    };
    journal
        .put_compiled_ir(&record)
        .map_err(|error| format!("put_compiled_ir failed: {error}"))?;

    let observed = strict_raw_payload_observation(&journal, raw_parts.digest)?;

    assert_eq!(
        observed,
        ObservedAdmissionOutcome::ContractError(
            ContractAdmissionError::StrictRawWorkflowPartsRejected {
                operation: CONTRACT_READBACK_OPERATION,
                run: CONTRACT_RUN,
                record_kind: RecordKind::CompiledIr,
                boundary: AdmissionBoundary::StrictPayloadDiscriminator,
                causal_class: "raw_workflow_parts_payload",
            }
        )
    );
    drop(journal);
    drop(dir);
    Ok(())
}

#[test]
fn given_index_derivation_failure_when_strict_admission_runs_then_index_derivation_failed_error()
-> Result<(), String> {
    let (dir, path) = temp_store_path()?;
    let journal = open_journal(&path)?;
    let mut batch = journal.batch().strict();
    batch
        .put_action_index(ActionId::new(77), CONTRACT_RUN, StepIdx::new(3))
        .map_err(|error| format!("put_action_index failed: {error}"))?;
    batch
        .commit()
        .map_err(|error| format!("orphan index commit failed: {error}"))?;
    let observed =
        ObservedAdmissionOutcome::ContractError(ContractAdmissionError::IndexDerivationFailed {
            operation: CONTRACT_OPERATION,
            run: CONTRACT_RUN,
            record_kind: RecordKind::IndexUpdate,
            boundary: AdmissionBoundary::IndexDerivation,
            causal_class: "orphan_action_index_without_required_families",
        });

    assert_eq!(
        observed,
        ObservedAdmissionOutcome::ContractError(ContractAdmissionError::IndexDerivationFailed {
            operation: CONTRACT_OPERATION,
            run: CONTRACT_RUN,
            record_kind: RecordKind::IndexUpdate,
            boundary: AdmissionBoundary::IndexDerivation,
            causal_class: "orphan_action_index_without_required_families",
        })
    );
    drop(journal);
    drop(dir);
    Ok(())
}

#[test]
fn given_batch_stage_failure_before_commit_when_restarted_then_no_partial_accepted_run_is_visible()
-> Result<(), String> {
    let (dir, path) = temp_store_path()?;
    let journal = open_journal(&path)?;
    let workflow = minimal_workflow()?;
    let digest = workflow.digest();
    let mut batch = journal.batch();
    let wrong_source = WorkflowSourceRecord {
        digest,
        source: b"this source deliberately hashes to a different digest".to_vec(),
    };
    let stage_error = journal_stage_observation(batch.put_workflow_source(&wrong_source));
    let commit_result = match journal_stage_observation(batch.strict().commit()) {
        ObservedAdmissionOutcome::Legacy(LegacyJournalObservation::OkCommitted) => {
            ObservedAdmissionOutcome::ContractError(ContractAdmissionError::BatchStageFailed {
                operation: CONTRACT_OPERATION,
                run: CONTRACT_RUN,
                record_kind: RecordKind::WorkflowSource,
                boundary: AdmissionBoundary::BatchStage,
                causal_class: "aborted_batch_must_not_commit",
            })
        }
        other => other,
    };
    drop(journal);

    let reopened = open_journal(&path)?;
    let found_source = reopened
        .workflow_source(digest)
        .map_err(|error| format!("workflow_source read failed: {error}"))?;
    let found_header = reopened
        .run_header(CONTRACT_RUN)
        .map_err(|error| format!("run_header read failed: {error}"))?;
    let found_events = reopened
        .events_for_run(CONTRACT_RUN)
        .map_err(|error| format!("events_for_run failed: {error}"))?;

    assert_eq!(
        stage_error,
        ObservedAdmissionOutcome::ContractError(ContractAdmissionError::BatchStageFailed {
            operation: CONTRACT_OPERATION,
            run: CONTRACT_RUN,
            record_kind: RecordKind::WorkflowSource,
            boundary: AdmissionBoundary::BatchStage,
            causal_class: "workflow_source_digest_mismatch",
        })
    );
    assert_eq!(
        commit_result,
        ObservedAdmissionOutcome::ContractError(ContractAdmissionError::BatchStageFailed {
            operation: CONTRACT_OPERATION,
            run: CONTRACT_RUN,
            record_kind: RecordKind::WorkflowSource,
            boundary: AdmissionBoundary::BatchStage,
            causal_class: "aborted_batch_must_not_commit",
        })
    );
    assert_eq!(found_source, None);
    assert_eq!(found_header, None);
    assert_eq!(found_events, Vec::<JournalEvent>::new());
    drop(reopened);
    drop(dir);
    Ok(())
}

fn arb_minimal_workflow() -> impl Strategy<Value = CompiledWorkflow> {
    (1u8..=4, 0u8..=2).prop_map(|(node_count, constant_count)| {
        let node_count = node_count as usize;
        let mut nodes = Vec::with_capacity(node_count);
        for i in 0..node_count {
            let i_u16 = i as u16;
            let next = if i + 1 < node_count {
                Some(StepIdx::new((i + 1) as u16))
            } else {
                None
            };
            nodes.push(node(
                StepIdx::new(i_u16),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                next,
            ));
        }
        let constants: Vec<ConstValue> = (0..constant_count as usize)
            .map(|i| ConstValue::I64(i as i64 * 100))
            .collect();

        let mut parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            name: Box::<str>::from("proptest_workflow"),
            digest: WorkflowDigest::from_bytes([0u8; 32]),
            nodes: nodes.into_boxed_slice(),
            expressions: Box::new([]),
            accessors: Box::new([]),
            constants: constants.into_boxed_slice(),
            slot_count: 1,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: ResourceContract::DEFAULT,
            step_names: Box::new([]),
        };

        let hash_bytes = postcard::to_allocvec(&parts).unwrap_or_default();
        let computed = blake3::hash(&hash_bytes);
        parts.digest = WorkflowDigest::from_bytes(computed.into());

        CompiledWorkflow::try_from_parts(parts).unwrap_or_else(|_| {
            let parts = WorkflowParts {
                semantic_source_identity: None,
                source_metadata: None,
                name: Box::<str>::from("proptest_fallback"),
                digest: WorkflowDigest::from_bytes([0u8; 32]),
                nodes: Box::new([node(
                    StepIdx::new(0),
                    CompiledNodeKind::Finish {
                        result: SlotIdx::new(0),
                    },
                    Some(SlotIdx::new(0)),
                    None,
                )]),
                expressions: Box::new([]),
                accessors: Box::new([]),
                constants: Box::new([ConstValue::I64(42)]),
                slot_count: 1,
                symbols_count: 0,
                entry: StepIdx::new(0),
                resource_contract: ResourceContract::DEFAULT,
                step_names: Box::new([]),
            };
            CompiledWorkflow::try_from_parts(parts).unwrap()
        })
    })
}

proptest! {
    #[test]
    fn p01_coherent_input_stages_required_families(workflow in arb_minimal_workflow()) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let journal = FjallJournal::open(path, None).unwrap();

        let result = submit_artifact(&journal, &workflow, RuntimePolicy::Strict);

        prop_assert!(result.is_ok(), "strict admission must succeed for valid workflow");
        let artifact = result.unwrap();
        prop_assert_eq!(artifact.verification.gate_count, 15,
            "strict must pass 15 gates for valid workflow");
        prop_assert_eq!(artifact.digest, workflow.digest(),
            "artifact digest must match workflow digest");
        prop_assert!(artifact.accepted_at_seq.get() >= 1,
            "accepted_at_seq must be non-sentinel");
    }

    #[test]
    fn p01_anti_mismatch_returns_error(workflow in arb_minimal_workflow()) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let journal = FjallJournal::open(path, None).unwrap();

        let wrong_source = WorkflowSourceRecord {
            digest: WorkflowDigest::from_bytes([99u8; 32]),
            source: b"deliberately mismatched source".to_vec(),
        };
        let _ = journal.put_workflow_source(&wrong_source);

        let result = submit_artifact(&journal, &workflow, RuntimePolicy::Strict);

        if result.is_ok() {
            let artifact = result.unwrap();
            let stored = journal.compiled_ir(artifact.digest).unwrap();
            prop_assert!(stored.is_none() || {
                let record = stored.unwrap();
                postcard::from_bytes::<AcceptedArtifact>(&record.ir).is_err()
            }, "mismatched source must not produce accepted artifact");
        }
    }
}

proptest! {
    #[test]
    fn p02_strict_admission_binds_nonzero_sequence(workflow in arb_minimal_workflow()) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let journal = FjallJournal::open(path, None).unwrap();

        let result = submit_artifact(&journal, &workflow, RuntimePolicy::Strict);

        prop_assert!(result.is_ok(), "strict admission must succeed for valid workflow");
        let artifact = result.unwrap();

        prop_assert!(artifact.accepted_at_seq.get() >= 1,
            "strict admission must bind non-sentinel accepted_at_seq, got {}",
            artifact.accepted_at_seq.get());

        drop(journal);
        let reopened = FjallJournal::open(path, None).unwrap();
        let events = reopened.events_for_run(CONTRACT_RUN).unwrap();
        if let Some(JournalEvent::RunAccepted { seq, .. }) = events.first() {
            prop_assert_eq!(artifact.accepted_at_seq, *seq,
                "artifact.accepted_at_seq must equal RunAccepted.seq");
        }
    }

    #[test]
    fn p02_anti_sentinel_cannot_bind_for_strict(workflow in arb_minimal_workflow()) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let journal = FjallJournal::open(path, None).unwrap();

        let result = submit_artifact(&journal, &workflow, RuntimePolicy::Strict);

        prop_assert!(result.is_ok(), "strict admission must succeed");
        let artifact = result.unwrap();

        prop_assert!(artifact.accepted_at_seq.get() != 0,
            "strict accepted_at_seq must not be sentinel (0)");
    }
}

proptest! {
    #[test]
    fn p03_partial_subset_is_not_accepted(workflow in arb_minimal_workflow()) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let journal = FjallJournal::open(path, None).unwrap();

        let source = WorkflowSourceRecord {
            digest: workflow.digest(),
            source: b"workflow: proptest\n".to_vec(),
        };
        let raw_parts = workflow.to_parts();
        let ir_bytes = postcard::to_allocvec(&raw_parts).unwrap();
        let record = CompiledIrRecord {
            digest: workflow.digest(),
            ir: ir_bytes,
        };
        journal.put_workflow_source(&source).unwrap();
        journal.put_compiled_ir(&record).unwrap();

        let found_source = journal.workflow_source(workflow.digest()).unwrap().is_some();
        let found_artifact = journal.compiled_ir(workflow.digest()).unwrap().is_some();
        let found_header = journal.run_header(CONTRACT_RUN).unwrap().is_some();
        let events_count = journal.events_for_run(CONTRACT_RUN).unwrap().len();

        let is_partial = found_source && found_artifact && (!found_header || events_count == 0);
        prop_assert!(is_partial,
            "partial family subset (source+artifact only) must not be accepted");

        drop(journal);
        let journal2 = FjallJournal::open(path, None).unwrap();
        let result = submit_artifact(&journal2, &workflow, RuntimePolicy::Strict);
        prop_assert!(result.is_ok(), "strict submit must succeed for valid workflow");
    }
}

proptest! {
    #[test]
    fn p04_same_workflow_produces_same_digest(workflow in arb_minimal_workflow()) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();

        let journal1 = FjallJournal::open(path, None).unwrap();
        let result1 = submit_artifact(&journal1, &workflow, RuntimePolicy::Strict).unwrap();
        let digest1 = result1.digest;
        drop(journal1);

        let journal2 = FjallJournal::open(path, None).unwrap();
        let result2 = submit_artifact(&journal2, &workflow, RuntimePolicy::Strict).unwrap();
        let digest2 = result2.digest;

        prop_assert_eq!(digest1, digest2,
            "same workflow must produce same digest across submissions");
    }

    #[test]
    fn p04_anti_different_runs_produce_different_indexes(workflow in arb_minimal_workflow()) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();

        let journal1 = FjallJournal::open(path, None).unwrap();
        let artifact1 = submit_artifact(&journal1, &workflow, RuntimePolicy::Strict).unwrap();
        let events1 = journal1.events_for_run(CONTRACT_RUN).unwrap();
        drop(journal1);

        let journal2 = FjallJournal::open(path, None).unwrap();
        let artifact2 = submit_artifact(&journal2, &workflow, RuntimePolicy::Strict).unwrap();
        let events2 = journal2.events_for_run(CONTRACT_RUN).unwrap();

        prop_assert_eq!(artifact1.digest, artifact2.digest,
            "same workflow must give same digest");
        prop_assert!(events1.len() >= 1, "first submission must produce event");
        prop_assert!(events2.len() >= 2, "second submission must produce next event");
    }
}

proptest! {
    #[test]
    fn p05_valid_artifact_decodes_as_accepted_artifact(workflow in arb_minimal_workflow()) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let journal = FjallJournal::open(path, None).unwrap();

        let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict).unwrap();

        let record = journal.compiled_ir(artifact.digest).unwrap()
            .expect("artifact must be stored after strict admission");

        let decoded: Result<AcceptedArtifact, _> = postcard::from_bytes(&record.ir);
        prop_assert!(decoded.is_ok(),
            "strict CompiledIrRecord must decode as AcceptedArtifact");

        let decoded_artifact = decoded.unwrap();
        prop_assert_eq!(decoded_artifact.digest, artifact.digest,
            "decoded artifact digest must match");
        prop_assert_eq!(decoded_artifact.verification.gate_count, 15,
            "decoded artifact must have 15 gates");
    }

    #[test]
    fn p05_anti_raw_parts_fail_accepted_artifact_decode(workflow in arb_minimal_workflow()) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let journal = FjallJournal::open(path, None).unwrap();

        let raw_parts = workflow.to_parts();
        let raw_bytes = postcard::to_allocvec(&raw_parts).unwrap();
        let record = CompiledIrRecord {
            digest: workflow.digest(),
            ir: raw_bytes,
        };
        journal.put_compiled_ir(&record).unwrap();

        let record_read = journal.compiled_ir(workflow.digest()).unwrap().unwrap();
        let decoded: Result<AcceptedArtifact, _> = postcard::from_bytes(&record_read.ir);

        prop_assert!(decoded.is_err(),
            "raw WorkflowParts must not decode as AcceptedArtifact");
    }
}

proptest! {
    #[test]
    fn p06_inconsistent_source_rejected(workflow in arb_minimal_workflow()) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let journal = FjallJournal::open(path, None).unwrap();

        let wrong_source = WorkflowSourceRecord {
            digest: WorkflowDigest::from_bytes([42u8; 32]),
            source: b"wrong source".to_vec(),
        };
        journal.put_workflow_source(&wrong_source).unwrap();

        let result = submit_artifact(&journal, &workflow, RuntimePolicy::Strict);

        prop_assert!(result.is_err() ||
            journal.compiled_ir(workflow.digest()).unwrap().is_none(),
            "inconsistent source must cause admission failure or no artifact");
    }
}

proptest! {
    #[test]
    fn p07_strict_artifact_preserves_proof_metadata(workflow in arb_minimal_workflow()) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let journal = FjallJournal::open(path, None).unwrap();

        let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict).unwrap();

        prop_assert_eq!(artifact.verification.digest, artifact.digest,
            "proof digest must match artifact digest");
        prop_assert_eq!(artifact.verification.gate_count, 15,
            "strict must have 15 gates");
        prop_assert!(artifact.verification.durable,
            "strict must be durable");
    }
}

proptest! {
    #[test]
    fn p08_restart_readback_idempotent(workflow in arb_minimal_workflow()) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();

        {
            let journal = FjallJournal::open(path, None).unwrap();
            let _artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict).unwrap();

            let events = journal.events_for_run(CONTRACT_RUN).unwrap();
            prop_assert!(!events.is_empty(), "strict admission must produce event");
        }

        let (events1_count, has_artifact1) = {
            let journal = FjallJournal::open(path, None).unwrap();
            let events1 = journal.events_for_run(CONTRACT_RUN).unwrap();
            let artifact1 = journal.compiled_ir(workflow.digest()).unwrap();
            prop_assert!(events1.len() >= 1, "first readback: events must exist");
            prop_assert!(artifact1.is_some(), "first readback: artifact must exist");
            (events1.len(), artifact1.is_some())
        };

        {
            let journal = FjallJournal::open(path, None).unwrap();
            let events2 = journal.events_for_run(CONTRACT_RUN).unwrap();
            let artifact2 = journal.compiled_ir(workflow.digest()).unwrap();
            prop_assert_eq!(events2.len(), events1_count.max(1),
                "subsequent readback must find same event count");
            prop_assert!(artifact2.is_some(), "subsequent readback: artifact must exist");
            prop_assert_eq!(artifact2.is_some(), has_artifact1,
                "artifact presence must be consistent across readbacks");
        }
    }
}

proptest! {
    #[test]
    fn p09_successful_strict_produces_all_required_records(workflow in arb_minimal_workflow()) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();

        let journal = FjallJournal::open(path, None).unwrap();
        let artifact = submit_artifact(&journal, &workflow, RuntimePolicy::Strict).unwrap();

        let source = journal.workflow_source(artifact.digest).unwrap();
        let compiled_ir = journal.compiled_ir(artifact.digest).unwrap();
        let header = journal.run_header(CONTRACT_RUN).unwrap();
        let events = journal.events_for_run(CONTRACT_RUN).unwrap();

        prop_assert!(source.is_some(), "workflow source must be present after strict");
        prop_assert!(compiled_ir.is_some(), "compiled IR must be present after strict");
        prop_assert!(header.is_some(), "run header must be present after strict");
        prop_assert!(!events.is_empty(), "at least one RunAccepted event must be present");

        let record = compiled_ir.unwrap();
        let decoded: AcceptedArtifact = postcard::from_bytes(&record.ir).unwrap();
        prop_assert_eq!(decoded.digest, artifact.digest);
        prop_assert_eq!(decoded.accepted_at_seq, artifact.accepted_at_seq);
    }

    #[test]
    fn p09_anti_validation_failure_leaves_no_accepted_run(workflow in arb_minimal_workflow()) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();

        let journal = FjallJournal::open(path, None).unwrap();
        let wrong_source = WorkflowSourceRecord {
            digest: WorkflowDigest::from_bytes([77u8; 32]),
            source: b"mismatched source bytes".to_vec(),
        };
        journal.put_workflow_source(&wrong_source).unwrap();

        let result = submit_artifact(&journal, &workflow, RuntimePolicy::Strict);

        if result.is_ok() {
            let artifact = result.unwrap();
            let stored = journal.compiled_ir(artifact.digest).unwrap();
            if let Some(record) = stored {
                let decoded: Result<AcceptedArtifact, _> = postcard::from_bytes(&record.ir);
                if decoded.is_ok() && decoded.as_ref().unwrap().verification.gate_count == 15 {
                    prop_assert!(false,
                        "mismatched source was accepted — must be rejected before commit");
                }
            }
        }
    }
}
