#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq, try_assert_ne};

use vb_core::{RunId, SlotIdx, StepIdx, WorkflowDigest, WorkflowId};
use vb_storage::{
    BlobRecord, CompiledIrRecord, EventSeq, FjallJournal, JournalEvent, RunHeaderRecord,
    WorkflowSourceRecord,
};

const TEST_RUN: RunId = RunId::new(1);

const TEST_DIGEST: [u8; 32] = [0xAB; 32];

fn err<E: std::fmt::Debug>(e: E) -> String {
    format!("{e:?}")
}

fn temp_journal() -> Result<(tempfile::TempDir, FjallJournal), String> {
    let temp = tempfile::tempdir().map_err(err)?;
    let journal = FjallJournal::open(temp.path(), None).map_err(err)?;
    Ok((temp, journal))
}

#[test]
fn run_event_contract_append_range_point_reopen() -> Result<(), String> {
    let (temp, journal) = temp_journal()?;
    let path = temp.path().to_path_buf();

    let events = vec![
        JournalEvent::RunAccepted {
            run: TEST_RUN,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes(TEST_DIGEST),
        },
        JournalEvent::StepStarted {
            run: TEST_RUN,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run: TEST_RUN,
            seq: EventSeq::new(2),
            step: StepIdx::new(0),
            output: SlotIdx::new(0),
        },
    ];

    for event in &events {
        journal.append_journaled(event).map_err(err)?;
    }

    let all_events = journal.events_for_run(TEST_RUN).map_err(err)?;
    try_assert_eq!(all_events.len(), 3, "should recover all 3 events")?;

    let event_seq_1 = journal.events_for_run(TEST_RUN).map_err(err)?;
    try_assert_eq!(
        event_seq_1.get(1).map(|e| e.seq()),
        Some(EventSeq::new(1)),
        "seq 1 event should be at index 1"
    )?;

    drop(journal);
    let reopened = FjallJournal::open(&path, None).map_err(err)?;
    let recovered_events = reopened.events_for_run(TEST_RUN).map_err(err)?;
    try_assert_eq!(
        recovered_events.len(),
        3,
        "all events should survive reopen"
    )?;
    Ok(())
}

#[test]
fn blob_contract_write_read_digest_reopen() -> Result<(), String> {
    let (temp, journal) = temp_journal()?;
    let path = temp.path().to_path_buf();

    let blob_bytes = b"test blob payload for contract verification".to_vec();
    let blob_digest: [u8; 32] = blake3::hash(&blob_bytes).into();

    let record = BlobRecord {
        digest: blob_digest,
        bytes: blob_bytes.clone(),
    };
    journal.put_blob(&record).map_err(err)?;

    let loaded = journal
        .blob(blob_digest)
        .map_err(err)?
        .ok_or_else(|| "blob should exist after put".to_string())?;
    try_assert_eq!(loaded.bytes, blob_bytes, "blob content should match")?;

    let wrong_digest: [u8; 32] = [0xFF; 32];
    let result = journal.blob(wrong_digest);
    ensure!(
        result.map_err(err)?.is_none(),
        "wrong digest should return None"
    )?;

    drop(journal);
    let reopened = FjallJournal::open(&path, None).map_err(err)?;
    let recovered = reopened
        .blob(blob_digest)
        .map_err(err)?
        .ok_or_else(|| "blob should exist after reopen".to_string())?;
    try_assert_eq!(
        recovered.bytes,
        blob_bytes,
        "recovered blob should match original"
    )?;
    Ok(())
}

#[test]
fn invalid_key_prefix_returns_typed_error() -> Result<(), String> {
    let (_temp, journal) = temp_journal()?;

    let result = journal.run_header(RunId::new(0));

    ensure!(
        result.is_err(),
        "run_id=0 should return a typed error (contract violation), \
         but currently returns Ok(None) - contract-pack runner must enforce run_id validity"
    )?;
    Ok(())
}

#[test]
fn missing_compiled_ir_digest_returns_none() -> Result<(), String> {
    let (_temp, journal) = temp_journal()?;

    let ir_bytes = b"test compiled ir payload".to_vec();
    let ir_digest = WorkflowDigest::from_bytes(blake3::hash(&ir_bytes).into());

    let ir_record = CompiledIrRecord {
        digest: ir_digest,
        ir: ir_bytes,
    };
    journal.put_compiled_ir(&ir_record).map_err(err)?;

    let missing_digest = WorkflowDigest::from_bytes([0xCC; 32]);
    let result = journal.compiled_ir(missing_digest);

    ensure!(
        result.map_err(err)?.is_none(),
        "missing digest should return Ok(None), not an error"
    )?;
    Ok(())
}

#[test]
fn empty_keyspace_range_returns_no_rows() -> Result<(), String> {
    let (_temp, journal) = temp_journal()?;

    let empty_run = RunId::new(99999);
    let events = journal.events_for_run(empty_run).map_err(err)?;
    ensure!(events.is_empty(), "empty run should return no events")?;

    let missing_blob_digest: [u8; 32] = [0xAA; 32];
    let blob_result = journal.blob(missing_blob_digest);
    ensure!(
        blob_result.map_err(err)?.is_none(),
        "missing blob should return None"
    )?;

    let missing_ir_digest = WorkflowDigest::from_bytes([0xDD; 32]);
    let ir_result = journal.compiled_ir(missing_ir_digest);
    ensure!(
        ir_result.map_err(err)?.is_none(),
        "missing compiled_ir should return None"
    )?;

    let missing_run = RunId::new(88888);
    let header_result = journal.run_header(missing_run);
    ensure!(
        header_result.map_err(err)?.is_none(),
        "missing run_header should return None"
    )?;
    Ok(())
}

#[test]
fn delete_retention_boundary_removes_expected_keys_only() -> Result<(), String> {
    let (temp, journal) = temp_journal()?;

    let blob1_bytes = b"blob one".to_vec();
    let blob1_digest: [u8; 32] = blake3::hash(&blob1_bytes).into();
    let blob2_bytes = b"blob two".to_vec();
    let blob2_digest: [u8; 32] = blake3::hash(&blob2_bytes).into();
    let blob3_bytes = b"blob three".to_vec();
    let blob3_digest: [u8; 32] = blake3::hash(&blob3_bytes).into();

    journal
        .put_blob(&BlobRecord {
            digest: blob1_digest,
            bytes: blob1_bytes.clone(),
        })
        .map_err(err)?;
    journal
        .put_blob(&BlobRecord {
            digest: blob2_digest,
            bytes: blob2_bytes.clone(),
        })
        .map_err(err)?;
    journal
        .put_blob(&BlobRecord {
            digest: blob3_digest,
            bytes: blob3_bytes.clone(),
        })
        .map_err(err)?;

    ensure!(
        journal.blob(blob1_digest).map_err(err)?.is_some(),
        "blob1 should exist"
    )?;
    ensure!(
        journal.blob(blob2_digest).map_err(err)?.is_some(),
        "blob2 should exist"
    )?;
    ensure!(
        journal.blob(blob3_digest).map_err(err)?.is_some(),
        "blob3 should exist"
    )?;

    let trim_result = journal.trim_blob(blob2_digest);
    ensure!(
        trim_result.is_ok(),
        "trim_blob should succeed for existing blob"
    )?;

    let blob2_lookup = journal.blob(blob2_digest);
    ensure!(
        blob2_lookup.map_err(err)?.is_none(),
        "blob2 should be deleted after trim_blob"
    )?;
    ensure!(
        journal.blob(blob1_digest).map_err(err)?.is_some(),
        "blob1 should be unaffected by blob2 deletion"
    )?;
    ensure!(
        journal.blob(blob3_digest).map_err(err)?.is_some(),
        "blob3 should be unaffected by blob2 deletion"
    )?;

    drop(journal);
    let reopened = FjallJournal::open(temp.path(), None).map_err(err)?;
    ensure!(
        reopened.blob(blob1_digest).map_err(err)?.is_some(),
        "blob1 should persist after reopen"
    )?;
    ensure!(
        reopened.blob(blob2_digest).map_err(err)?.is_none(),
        "blob2 should remain deleted after reopen"
    )?;
    ensure!(
        reopened.blob(blob3_digest).map_err(err)?.is_some(),
        "blob3 should persist after reopen"
    )?;
    Ok(())
}

#[test]
fn range_scan_detects_mixed_prefix_keys() -> Result<(), String> {
    let (_temp, journal) = temp_journal()?;

    let run_a = RunId::new(100);
    let run_b = RunId::new(200);

    journal
        .append_journaled(&JournalEvent::RunAccepted {
            run: run_a,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0xAA; 32]),
        })
        .map_err(err)?;
    journal
        .append_journaled(&JournalEvent::RunAccepted {
            run: run_b,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0xBB; 32]),
        })
        .map_err(err)?;

    let events_a = journal.events_for_run(run_a).map_err(err)?;
    try_assert_eq!(events_a.len(), 1, "run_a should have exactly 1 event")?;
    try_assert_eq!(
        events_a.first().map(|e| e.run_id()),
        Some(run_a),
        "event should belong to run_a"
    )?;

    let events_b = journal.events_for_run(run_b).map_err(err)?;
    try_assert_eq!(events_b.len(), 1, "run_b should have exactly 1 event")?;
    try_assert_eq!(
        events_b.first().map(|e| e.run_id()),
        Some(run_b),
        "event should belong to run_b"
    )?;
    Ok(())
}

#[test]
fn compiled_ir_artifact_verification_contract() -> Result<(), String> {
    let (_temp, journal) = temp_journal()?;

    let ir_content = b"valid compiled workflow ir bytes".to_vec();
    let ir_digest = WorkflowDigest::from_bytes(blake3::hash(&ir_content).into());

    let ir_record = CompiledIrRecord {
        digest: ir_digest,
        ir: ir_content.clone(),
    };
    journal.put_compiled_ir(&ir_record).map_err(err)?;

    let retrieved = journal
        .compiled_ir(ir_digest)
        .map_err(err)?
        .ok_or_else(|| "compiled_ir should exist after put".to_string())?;
    try_assert_eq!(
        retrieved.ir,
        ir_content,
        "retrieved IR should match original"
    )?;
    try_assert_eq!(
        retrieved.digest,
        ir_digest,
        "retrieved digest should match original"
    )?;

    let tampered_digest = WorkflowDigest::from_bytes([0x11; 32]);
    let tampered_result = journal.compiled_ir(tampered_digest);
    ensure!(
        tampered_result.map_err(err)?.is_none(),
        "tampered digest should not find artifact"
    )?;
    Ok(())
}

#[test]
fn workflow_source_artifact_verification_contract() -> Result<(), String> {
    let (_temp, journal) = temp_journal()?;

    let source_content = b"version: velvet-ballistics/v1\nname: test".to_vec();
    let source_digest = WorkflowDigest::from_bytes(blake3::hash(&source_content).into());

    let source_record = WorkflowSourceRecord {
        digest: source_digest,
        source: source_content.clone(),
    };
    journal.put_workflow_source(&source_record).map_err(err)?;

    let retrieved = journal
        .workflow_source(source_digest)
        .map_err(err)?
        .ok_or_else(|| "workflow_source should exist after put".to_string())?;
    try_assert_eq!(
        retrieved.source,
        source_content,
        "retrieved source should match original"
    )?;
    try_assert_eq!(
        retrieved.digest,
        source_digest,
        "retrieved digest should match original"
    )?;
    Ok(())
}

#[test]
fn run_header_persistence_contract() -> Result<(), String> {
    let (temp, journal) = temp_journal()?;

    let run_id = RunId::new(42);
    let workflow_id = WorkflowId::new(7);
    let compiled_digest = WorkflowDigest::from_bytes([0x99; 32]);

    let header = RunHeaderRecord {
        run: run_id,
        workflow_id,
        compiled_digest,
        status: 1,
        accepted_at_ms: 1234567890,
    };
    journal.put_run_header(&header).map_err(err)?;

    let retrieved = journal
        .run_header(run_id)
        .map_err(err)?
        .ok_or_else(|| "run_header should exist after put".to_string())?;
    try_assert_eq!(retrieved.run, run_id, "run id should match")?;
    try_assert_eq!(
        retrieved.workflow_id,
        workflow_id,
        "workflow_id should match"
    )?;
    try_assert_eq!(
        retrieved.compiled_digest,
        compiled_digest,
        "compiled_digest should match"
    )?;

    drop(journal);
    let reopened = FjallJournal::open(temp.path(), None).map_err(err)?;
    let recovered = reopened
        .run_header(run_id)
        .map_err(err)?
        .ok_or_else(|| "run_header should exist after reopen".to_string())?;
    try_assert_eq!(recovered.run, run_id, "recovered run id should match")?;
    try_assert_eq!(
        recovered.accepted_at_ms,
        1234567890,
        "recovered timestamp should match"
    )?;
    Ok(())
}

#[test]
fn multiple_runs_event_isolation_contract() -> Result<(), String> {
    let (_temp, journal) = temp_journal()?;

    let run_1 = RunId::new(1001);
    let run_2 = RunId::new(1002);
    let run_3 = RunId::new(1003);

    journal
        .append_journaled(&JournalEvent::RunAccepted {
            run: run_1,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0x01; 32]),
        })
        .map_err(err)?;
    journal
        .append_journaled(&JournalEvent::StepStarted {
            run: run_1,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        })
        .map_err(err)?;

    journal
        .append_journaled(&JournalEvent::RunAccepted {
            run: run_2,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0x02; 32]),
        })
        .map_err(err)?;
    journal
        .append_journaled(&JournalEvent::StepStarted {
            run: run_2,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        })
        .map_err(err)?;

    journal
        .append_journaled(&JournalEvent::RunAccepted {
            run: run_3,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0x03; 32]),
        })
        .map_err(err)?;
    journal
        .append_journaled(&JournalEvent::StepStarted {
            run: run_3,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        })
        .map_err(err)?;

    for run in [run_1, run_2, run_3] {
        let events = journal.events_for_run(run).map_err(err)?;
        try_assert_eq!(events.len(), 2, "each run should have exactly 2 events")?;
    }

    let run_1_events = journal.events_for_run(run_1).map_err(err)?;
    let run_2_events = journal.events_for_run(run_2).map_err(err)?;
    let run_3_events = journal.events_for_run(run_3).map_err(err)?;

    try_assert_eq!(
        run_1_events.first().map(|e| e.seq()),
        Some(EventSeq::new(0)),
        "run_1 first event should be at seq 0"
    )?;
    try_assert_eq!(
        run_2_events.first().map(|e| e.seq()),
        Some(EventSeq::new(0)),
        "run_2 first event should be at seq 0"
    )?;
    try_assert_eq!(
        run_3_events.first().map(|e| e.seq()),
        Some(EventSeq::new(0)),
        "run_3 first event should be at seq 0"
    )?;

    let run_1_digest = match run_1_events
        .first()
        .ok_or_else(|| "missing run_1 first event".to_string())?
    {
        JournalEvent::RunAccepted { workflow, .. } => *workflow,
        other => {
            return Err(format!(
                "first event of run_1 should be RunAccepted, got {other:?}"
            ));
        }
    };
    let run_2_digest = match run_2_events
        .first()
        .ok_or_else(|| "missing run_2 first event".to_string())?
    {
        JournalEvent::RunAccepted { workflow, .. } => *workflow,
        other => {
            return Err(format!(
                "first event of run_2 should be RunAccepted, got {other:?}"
            ));
        }
    };
    let run_3_digest = match run_3_events
        .first()
        .ok_or_else(|| "missing run_3 first event".to_string())?
    {
        JournalEvent::RunAccepted { workflow, .. } => *workflow,
        other => {
            return Err(format!(
                "first event of run_3 should be RunAccepted, got {other:?}"
            ));
        }
    };

    try_assert_ne!(
        run_1_digest,
        run_2_digest,
        "run_1 and run_2 should have different workflow digests"
    )?;
    try_assert_ne!(
        run_1_digest,
        run_3_digest,
        "run_1 and run_3 should have different workflow digests"
    )?;
    try_assert_ne!(
        run_2_digest,
        run_3_digest,
        "run_2 and run_3 should have different workflow digests"
    )?;
    Ok(())
}
