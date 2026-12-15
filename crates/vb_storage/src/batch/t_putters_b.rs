#![forbid(unsafe_code)]
use super::*;

#[test]
fn batch_mixed_operations_across_keyspaces_commit_atomically() -> crate::test_assertions::TestResult
{
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(600);
    let digest = WorkflowDigest::from_bytes([0xCC; DIGEST_BYTES]);

    let source = b"batch mixed ops source".to_vec();
    let source_digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
    let workflow_record = WorkflowSourceRecord {
        digest: source_digest,
        source,
    };

    let ir = b"batch mixed ops ir".to_vec();
    let ir_digest = WorkflowDigest::from_bytes(blake3::hash(&ir).into());
    let ir_record = CompiledIrRecord {
        digest: ir_digest,
        ir,
    };

    let header = RunHeaderRecord {
        run,
        workflow_id: WorkflowId::new(42),
        compiled_digest: digest,
        status: 1,
        accepted_at_ms: 9999,
    };

    let event = make_event(run, 0);

    let mut batch = JournalWriteBatch::new(&journal);
    batch.put_workflow_source(&workflow_record)?;
    batch.put_compiled_ir(&ir_record)?;
    batch.put_run_header(&header)?;
    batch.append_event(&event)?;
    batch.put_status_index(IndexStatusState::Active, 100, run)?;
    batch.put_workflow_index(WorkflowId::new(42), run)?;
    batch.put_action_index(vb_core::ActionId::new(1), run, StepIdx::new(0))?;

    check_assert_eq!(batch.len(), 7, "batch should track 7 operations");
    batch.commit()?;

    check_condition!(
        journal.workflow_source(source_digest)?.is_some(),
        "workflow source should exist"
    );
    check_condition!(
        journal.compiled_ir(ir_digest)?.is_some(),
        "compiled IR should exist"
    );
    check_condition!(
        journal.run_header(run)?.is_some(),
        "run header should exist"
    );
    let events = journal.events_for_run(run)?;
    check_assert_eq!(events.len(), 1, "should have 1 event");
    Ok(())
}

#[test]
fn batch_put_workflow_source_rejects_digest_mismatch() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let source = b"real content".to_vec();
    let wrong_digest = WorkflowDigest::from_bytes([0xFF; DIGEST_BYTES]);
    let record = WorkflowSourceRecord {
        digest: wrong_digest,
        source,
    };

    let mut batch = JournalWriteBatch::new(&journal);
    let result = batch.put_workflow_source(&record);
    check_condition!(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        "batch must reject digest mismatch, got {:?}",
        result
    );
    check_assert_eq!(batch.len(), 0);
    Ok(())
}

#[test]
fn batch_put_blob_rejects_digest_mismatch() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let payload = vec![1, 2, 3];
    let wrong_digest: [u8; DIGEST_BYTES] = [0xFF; DIGEST_BYTES];
    let record = BlobRecord {
        digest: wrong_digest,
        bytes: payload,
    };

    let mut batch = JournalWriteBatch::new(&journal);
    let result = batch.put_blob(&record);
    check_condition!(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        "batch must reject blob digest mismatch, got {:?}",
        result
    );
    check_assert_eq!(batch.len(), 0);
    Ok(())
}

#[test]
fn batch_index_operations_increment_len_without_payloads() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(700);
    let wf = WorkflowId::new(10);
    let action = vb_core::ActionId::new(20);
    let step = StepIdx::new(1);

    let mut batch = JournalWriteBatch::new(&journal);
    batch.put_status_index(IndexStatusState::Completed, 5000, run)?;
    batch.put_workflow_index(wf, run)?;
    batch.put_action_index(action, run, step)?;
    check_assert_eq!(batch.len(), 3, "three index operations should yield len 3");
    check_condition!(!batch.is_empty());
    batch.commit()?;

    let mut status_count = 0usize;
    for item in journal.index_status.iter() {
        check_condition!(!item.key()?.is_empty());
        status_count = status_count.saturating_add(1);
    }
    check_assert_eq!(status_count, 1, "should have 1 status index marker");

    let mut wf_count = 0usize;
    for item in journal.index_workflow.iter() {
        check_condition!(!item.key()?.is_empty());
        wf_count = wf_count.saturating_add(1);
    }
    check_assert_eq!(wf_count, 1, "should have 1 workflow index marker");

    let mut action_count = 0usize;
    for item in journal.index_action.iter() {
        check_condition!(!item.key()?.is_empty());
        action_count = action_count.saturating_add(1);
    }
    check_assert_eq!(action_count, 1, "should have 1 action index marker");
    Ok(())
}

#[test]
fn batch_put_compiled_ir_commits_and_is_readable() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let ir = b"compiled-artifact-bytes".to_vec();
    let digest = WorkflowDigest::from_bytes(blake3::hash(&ir).into());
    let record = CompiledIrRecord {
        digest,
        ir: ir.clone(),
    };

    let mut batch = JournalWriteBatch::new(&journal);
    batch.put_compiled_ir(&record)?;
    batch.commit()?;

    let loaded = journal.compiled_ir(digest)?;
    let Some(found) = loaded else {
        return Err("compiled IR should be found after batch commit".into());
    };
    check_assert_eq!(found.ir, ir);
    Ok(())
}

#[test]
fn batch_index_key_error_aborts_commit() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(7777);

    let mut batch = JournalWriteBatch::new(&journal);
    let result = batch.put_status_index(IndexStatusState::Other(0), 1_000, run);
    check_condition!(
        matches!(result, Err(JournalError::IndexStatusStateCollision { .. })),
        "IndexStatusState::Other(0) must produce IndexStatusStateCollision, got {result:?}"
    );
    check_condition!(
        batch.is_aborted(),
        "key construction failure must set batch.aborted = true so commit() short-circuits"
    );

    let commit_result = batch.commit();
    check_condition!(
        matches!(commit_result, Err(JournalError::BatchAborted)),
        "aborted batch commit must return Err(JournalError::BatchAborted), got {commit_result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_condition!(
        events.is_empty(),
        "aborted batch must persist nothing; got {} events",
        events.len()
    );
    Ok(())
}
