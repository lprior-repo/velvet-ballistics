#![forbid(unsafe_code)]
use super::*;

#[test]
fn commit_with_single_event_is_readable() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(100);
    let event = make_event(run, 0);

    let mut batch = JournalWriteBatch::new(&journal);
    batch.append_event(&event)?;
    check_assert_eq!(batch.len(), 1);
    batch.commit()?;

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        1,
        "should find 1 event after single-event batch commit"
    );
    check_assert_eq!(
        *events.first().ok_or("events fixture index out of range")?,
        event
    );
    Ok(())
}

#[test]
fn commit_with_multiple_events_is_readable() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(200);
    let e0 = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([0x11; DIGEST_BYTES]),
    };
    let e1 = JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(1),
        step: StepIdx::new(0),
        attempt: 1,
    };
    let e2 = JournalEvent::RunFinished {
        run,
        seq: EventSeq::new(2),
        result: SlotIdx::new(0),
        attempt: 1,
    };

    let mut batch = JournalWriteBatch::new(&journal);
    batch.append_event(&e0)?;
    batch.append_event(&e1)?;
    batch.append_event(&e2)?;
    check_assert_eq!(batch.len(), 3);
    batch.commit()?;

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        3,
        "should find 3 events after multi-event batch"
    );
    check_assert_eq!(
        *events.first().ok_or("events fixture index out of range")?,
        e0
    );
    check_assert_eq!(
        *events.get(1).ok_or("events fixture index out of range")?,
        e1
    );
    check_assert_eq!(
        *events.get(2).ok_or("events fixture index out of range")?,
        e2
    );
    Ok(())
}

#[test]
fn batch_put_workflow_source_with_valid_digest_commits() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let source = b"workflow: batch_test".to_vec();
    let digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
    let record = WorkflowSourceRecord {
        digest,
        source: source.clone(),
    };

    let mut batch = JournalWriteBatch::new(&journal);
    batch.put_workflow_source(&record)?;
    check_assert_eq!(batch.len(), 1);
    batch.commit()?;

    let loaded = journal.workflow_source(digest)?;
    let Some(found) = loaded else {
        return Err("workflow source should be found after batch commit".into());
    };
    check_assert_eq!(found.source, source);
    Ok(())
}

#[test]
fn batch_put_compiled_ir_with_valid_digest_commits() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let ir = b"compiled-batch-test".to_vec();
    let digest = WorkflowDigest::from_bytes(blake3::hash(&ir).into());
    let record = CompiledIrRecord {
        digest,
        ir: ir.clone(),
    };

    let mut batch = JournalWriteBatch::new(&journal);
    batch.put_compiled_ir(&record)?;
    check_assert_eq!(batch.len(), 1);
    batch.commit()?;

    let loaded = journal.compiled_ir(digest)?;
    let Some(found) = loaded else {
        return Err("compiled IR should be found after batch commit".into());
    };
    check_assert_eq!(found.ir, ir);
    Ok(())
}

#[test]
fn batch_put_run_header_commits_and_is_readable() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(300);
    let header = make_run_header(run);

    let mut batch = JournalWriteBatch::new(&journal);
    batch.put_run_header(&header)?;
    batch.commit()?;

    let loaded = journal.run_header(run)?;
    let Some(found) = loaded else {
        return Err("run header should be found after batch commit".into());
    };
    check_assert_eq!(found.run, run);
    check_assert_eq!(found.status, 1);
    Ok(())
}

#[test]
fn batch_put_snapshot_commits_and_is_readable() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(400);
    let workflow = WorkflowDigest::from_bytes([0x55; DIGEST_BYTES]);
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(5),
        workflow,
        slots: vec![1, 2, 3],
        taint: vec![0],
    };

    let mut batch = JournalWriteBatch::new(&journal);
    batch.put_snapshot(&snapshot)?;
    check_assert_eq!(batch.len(), 1);
    batch.commit()?;

    let loaded = journal
        .snapshot(run, EventSeq::new(5))?
        .ok_or("snapshot should exist")?;
    check_assert_eq!(loaded.run, run);
    check_assert_eq!(loaded.slots, vec![1, 2, 3]);
    check_assert_eq!(loaded.taint, vec![0]);
    Ok(())
}

#[test]
fn batch_put_blob_with_valid_digest_commits() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let payload = vec![0xCA, 0xFE];
    let digest: [u8; DIGEST_BYTES] = blake3::hash(&payload).into();
    let record = BlobRecord {
        digest,
        bytes: payload.clone(),
    };

    let mut batch = JournalWriteBatch::new(&journal);
    batch.put_blob(&record)?;
    check_assert_eq!(batch.len(), 1);
    batch.commit()?;

    let loaded = journal.blob(digest)?;
    let Some(found) = loaded else {
        return Err("blob should be found after batch commit".into());
    };
    check_assert_eq!(found.bytes, payload);
    Ok(())
}
