use super::*;
use crate::{
    EventSeq, FjallJournal, JournalError, JournalEvent, RunHeaderRecord, RunSnapshot,
    constants::DIGEST_BYTES,
};
use vb_core::{RunId, SlotIdx, StepIdx, WorkflowDigest, WorkflowId};

fn temp_journal() -> crate::test_assertions::TestResult<(tempfile::TempDir, FjallJournal)> {
    let temp = tempfile::tempdir()?;
    let journal = FjallJournal::open(temp.path(), None)?;
    Ok((temp, journal))
}

fn make_event(run: RunId, seq: u64) -> JournalEvent {
    JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(seq),
        workflow: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
    }
}

fn make_step_started(run: RunId, seq: u64, step: u16) -> JournalEvent {
    JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(step),
        attempt: 1,
    }
}

fn make_run_finished(run: RunId, seq: u64) -> JournalEvent {
    JournalEvent::RunFinished {
        run,
        seq: EventSeq::new(seq),
        result: SlotIdx::new(0),
        attempt: 1,
    }
}

fn write_header(
    journal: &FjallJournal,
    run: RunId,
    digest: WorkflowDigest,
) -> crate::test_assertions::TestResult {
    let header = RunHeaderRecord {
        run,
        workflow_id: WorkflowId::new(0),
        compiled_digest: digest,
        status: 0,
        accepted_at_ms: 0,
    };
    journal.put_run_header(&header)?;
    Ok(())
}

fn write_header_with_workflow(
    journal: &FjallJournal,
    run: RunId,
    workflow_id: WorkflowId,
    digest: WorkflowDigest,
    accepted_at_ms: u64,
) -> crate::test_assertions::TestResult {
    let header = RunHeaderRecord {
        run,
        workflow_id,
        compiled_digest: digest,
        status: 0,
        accepted_at_ms,
    };
    journal.put_run_header(&header)?;
    Ok(())
}

fn write_terminal_run_with_snapshot(
    journal: &FjallJournal,
    run: RunId,
    workflow_id: WorkflowId,
    digest: WorkflowDigest,
    accepted_at_ms: u64,
) -> crate::test_assertions::TestResult {
    let events: Vec<JournalEvent> = (0..3u16)
        .map(|step| {
            let i = u64::from(step);
            if i == 0 {
                make_event(run, i)
            } else if i == 2 {
                make_run_finished(run, i)
            } else {
                make_step_started(run, i, step.saturating_sub(1))
            }
        })
        .collect();
    journal.append_strict_batch(&events)?;
    write_header_with_workflow(journal, run, workflow_id, digest, accepted_at_ms)?;
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow: digest,
        slots: vec![0u8],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;
    Ok(())
}

fn write_non_terminal_run_with_snapshot(
    journal: &FjallJournal,
    run: RunId,
    workflow_id: WorkflowId,
    digest: WorkflowDigest,
    accepted_at_ms: u64,
) -> crate::test_assertions::TestResult {
    let events: Vec<JournalEvent> = (0..3u16)
        .map(|step| {
            let i = u64::from(step);
            if i == 0 {
                make_event(run, i)
            } else {
                make_step_started(run, i, step.saturating_sub(1))
            }
        })
        .collect();
    journal.append_strict_batch(&events)?;
    write_header_with_workflow(journal, run, workflow_id, digest, accepted_at_ms)?;
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow: digest,
        slots: vec![0u8],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;
    Ok(())
}

include!("tests/basic_trim.rs");
include!("tests/snapshot_and_retained.rs");
include!("tests/batch_and_fail_closed.rs");
include!("tests/retention_and_replay.rs");
include!("tests/diagnostics.rs");
include!("tests/retention_corruption.rs");
