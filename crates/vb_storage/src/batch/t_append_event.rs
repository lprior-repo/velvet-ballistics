#![forbid(unsafe_code)]
use super::*;

#[test]
fn batch_append_event_commits_and_is_readable() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(100);
    let event = make_event(run, 0);

    let mut batch = JournalWriteBatch::new(&journal);
    batch.append_event(&event)?;
    batch.commit()?;

    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(replayed.len(), 1, "should have 1 event after batch commit");
    check_assert_eq!(
        *replayed
            .first()
            .ok_or("replayed fixture index out of range")?,
        event
    );
    Ok(())
}

#[test]
fn batch_append_event_rejects_duplicate_event() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(200);
    let event = make_event(run, 0);

    let mut batch1 = JournalWriteBatch::new(&journal);
    batch1.append_event(&event)?;
    batch1.commit()?;

    let mut batch2 = JournalWriteBatch::new(&journal);
    let result = batch2.append_event(&event);
    check_condition!(
        matches!(result, Err(JournalError::DuplicateEvent { .. })),
        "duplicate event must be rejected with DuplicateEvent, got {:?}",
        result
    );
    check_assert_eq!(
        batch2.len(),
        0,
        "batch len should remain 0 after failed append"
    );
    Ok(())
}

#[test]
fn batch_append_event_rejects_invalid_event_without_staging() -> crate::test_assertions::TestResult
{
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(201);
    let event = JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(0),
        step: StepIdx::new(1),
        attempt: 0,
    };

    let mut batch = JournalWriteBatch::new(&journal);
    let result = batch.append_event(&event);

    check_condition!(
        matches!(result, Err(JournalError::InvalidEvent)),
        "invalid event must be rejected before staging, got {:?}",
        result
    );
    check_assert_eq!(batch.len(), 0);
    check_condition!(!batch.is_aborted());
    Ok(())
}

#[test]
fn len_equals_staged_count_after_random_operations() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(400);

    let mut batch = JournalWriteBatch::new(&journal);
    let mut expected_len = 0;

    for i in 0..3 {
        let evt = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(i),
            workflow: WorkflowDigest::from_bytes([0; 32]),
        };
        batch.append_event(&evt)?;
        expected_len += 1;
        check_assert_eq!(
            batch.len(),
            expected_len,
            "len() must equal staged count after each operation"
        );
    }

    let header = make_run_header(run);
    batch.put_run_header(&header)?;
    expected_len += 1;
    check_assert_eq!(batch.len(), expected_len);

    batch.commit()?;
    Ok(())
}

#[test]
fn is_empty_equals_len_zero_invariant() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(500);

    let mut batch = JournalWriteBatch::new(&journal);

    check_assert_eq!(
        (batch.len(), batch.is_empty()),
        (0, true),
        "is_empty() must match (len() == 0) for new batch"
    );

    batch.append_event(&make_event(run, 0))?;
    check_assert_eq!(
        (batch.len(), batch.is_empty()),
        (1, false),
        "is_empty() must match (len() == 0) after one operation"
    );

    batch.put_run_header(&make_run_header(run))?;
    check_assert_eq!(
        (batch.len(), batch.is_empty()),
        (2, false),
        "is_empty() must match (len() == 0) after multiple operations"
    );
    Ok(())
}

#[test]
fn batch_len_never_decreases() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(600);

    let mut batch = JournalWriteBatch::new(&journal);
    let mut prev_len = 0;

    let operations = 5;
    for i in 0..operations {
        let evt = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(i),
            workflow: WorkflowDigest::from_bytes([0; 32]),
        };
        batch.append_event(&evt)?;
        check_condition!(
            batch.len() > prev_len,
            "len() must increase monotonically, prev={}, new={}",
            prev_len,
            batch.len()
        );
        prev_len = batch.len();
    }

    batch.commit()?;
    Ok(())
}

#[test]
fn all_or_nothing_commit_across_keyspaces() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(800);
    let digest = WorkflowDigest::from_bytes([0xCC; DIGEST_BYTES]);

    let source = b"batch atomic test".to_vec();
    let source_digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
    let workflow_record = WorkflowSourceRecord {
        digest: source_digest,
        source,
    };

    let header = RunHeaderRecord {
        run,
        workflow_id: WorkflowId::new(42),
        compiled_digest: digest,
        status: 1,
        accepted_at_ms: 9999,
    };

    {
        let mut batch = JournalWriteBatch::new(&journal);
        batch.put_workflow_source(&workflow_record)?;
        batch.put_run_header(&header)?;
        batch.commit()?;
    }

    let ws_present = journal.workflow_source(source_digest)?.is_some();
    let header_present = journal.run_header(run)?.is_some();
    check_condition!(
        ws_present,
        "successful commit must publish the workflow source"
    );
    check_assert_eq!(
        ws_present,
        header_present,
        "commit must be all-or-nothing across keyspaces"
    );
    Ok(())
}

#[test]
fn digest_verification_mandatory_on_workflow_source() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let source = b"content to forge".to_vec();
    let forged_digest = WorkflowDigest::from_bytes([0xFF; 32]);

    let record = WorkflowSourceRecord {
        digest: forged_digest,
        source,
    };

    let mut batch = JournalWriteBatch::new(&journal);
    let result = batch.put_workflow_source(&record);
    check_condition!(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        "workflow_source digest verification must be mandatory"
    );
    Ok(())
}

#[test]
fn digest_verification_mandatory_on_blob() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let payload = vec![1, 2, 3, 4, 5];
    let forged_digest: [u8; DIGEST_BYTES] = [0xAB; 32];

    let record = BlobRecord {
        digest: forged_digest,
        bytes: payload,
    };

    let mut batch = JournalWriteBatch::new(&journal);
    let result = batch.put_blob(&record);
    check_condition!(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        "blob digest verification must be mandatory"
    );
    Ok(())
}
