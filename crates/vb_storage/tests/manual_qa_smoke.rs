#![forbid(unsafe_code)]

use vb_core::{RunId, SlotIdx, StepIdx, WorkflowDigest, WorkflowId};
use vb_storage::constants::DIGEST_BYTES;
use vb_storage::{EventSeq, JournalEvent, RunHeaderRecord, RunSnapshot};
use vb_storage::{FjallJournal, TrimError, TrimPolicy, TrimStatus, TrimmedRunResult};

fn check_trim(run: RunId, result: TrimmedRunResult, remaining: &[JournalEvent]) {
    assert_eq!(result.run, run);
    assert_eq!(result.status, TrimStatus::Trimmed);
    assert_eq!(result.deleted_count, 3);
    assert_eq!(remaining.len(), 2);
}

fn check_repeat_trim(run: RunId, first: TrimmedRunResult, second: TrimmedRunResult) {
    assert_eq!(first.run, run);
    assert_eq!(first.status, TrimStatus::Trimmed);
    assert_eq!(second.run, run);
    assert_eq!(second.status, TrimStatus::NoOp);
    assert_eq!(second.deleted_count, 0);
}

fn temp_journal() -> Result<(tempfile::TempDir, FjallJournal), Box<dyn std::error::Error>> {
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

fn make_step_started(run: RunId, seq: u64, step: u16, attempt: u16) -> JournalEvent {
    JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(step),
        attempt,
    }
}

fn make_run_finished(run: RunId, seq: u64, attempt: u16) -> JournalEvent {
    JournalEvent::RunFinished {
        run,
        seq: EventSeq::new(seq),
        result: SlotIdx::new(0),
        attempt,
    }
}

#[test]
fn smoke_happy_path_trim() -> Result<(), Box<dyn std::error::Error>> {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(1);
    let digest = WorkflowDigest::from_bytes([0xAB; DIGEST_BYTES]);

    let events: Vec<JournalEvent> = (0u16..6u16)
        .map(|i| {
            if i == 0 {
                make_event(run, u64::from(i))
            } else {
                make_step_started(run, u64::from(i), i.saturating_sub(1), i)
            }
        })
        .collect();
    journal.append_strict_batch(&events)?;

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(3),
        workflow: digest,
        slots: vec![0u8],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;

    let result = journal.trim_events_for_run(run, TrimPolicy::default())?;
    println!("Happy path trim result: {:?}", result);

    let remaining = journal.events_for_run(run)?;
    println!("Remaining events after trim: {}", remaining.len());
    check_trim(run, result, &remaining);
    Ok(())
}

#[test]
fn smoke_retention_policy_blocks() -> Result<(), Box<dyn std::error::Error>> {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(100);
    let workflow_id = WorkflowId::new(1);
    let digest = WorkflowDigest::from_bytes([0xCD; DIGEST_BYTES]);

    let events = vec![
        make_event(run, 0),
        make_step_started(run, 1, 0, 1),
        make_run_finished(run, 2, 1),
    ];
    journal.append_strict_batch(&events)?;

    let header = RunHeaderRecord {
        run,
        workflow_id,
        compiled_digest: digest,
        status: 0,
        accepted_at_ms: 1000,
    };
    journal.put_run_header(&header)?;

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow: digest,
        slots: vec![0u8],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;

    let policy = TrimPolicy {
        skip_noop_runs: true,
        retain_last_n_terminal: 5,
    };
    let result = journal.trim_events_for_run(run, policy);
    println!("Retention block result: {:?}", result);
    if !matches!(result, Err(TrimError::RetentionPolicyBlocks { .. })) {
        return Err(format!("expected retention policy block, got {result:?}").into());
    }
    Ok(())
}

#[test]
fn smoke_no_snapshot_fails_closed() -> Result<(), Box<dyn std::error::Error>> {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(200);

    let events = vec![make_event(run, 0), make_step_started(run, 1, 0, 1)];
    journal.append_strict_batch(&events)?;

    let result = journal.trim_events_for_run(run, TrimPolicy::default());
    println!("No snapshot result: {:?}", result);
    if !matches!(result, Err(TrimError::NoDurableSnapshot { .. })) {
        return Err(format!("expected missing durable snapshot, got {result:?}").into());
    }
    Ok(())
}

#[test]
fn smoke_idempotency() -> Result<(), Box<dyn std::error::Error>> {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(300);
    let digest = WorkflowDigest::from_bytes([0xEF; DIGEST_BYTES]);

    let events: Vec<JournalEvent> = (0u16..4u16)
        .map(|i| {
            if i == 0 {
                make_event(run, u64::from(i))
            } else {
                make_step_started(run, u64::from(i), i.saturating_sub(1), i)
            }
        })
        .collect();
    journal.append_strict_batch(&events)?;

    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(2),
        workflow: digest,
        slots: vec![0u8],
        taint: vec![],
    };
    journal.put_snapshot(&snapshot)?;

    let r1 = journal.trim_events_for_run(run, TrimPolicy::default())?;
    println!("First trim: {:?}", r1);

    let r2 = journal.trim_events_for_run(run, TrimPolicy::default())?;
    println!("Second trim: {:?}", r2);
    check_repeat_trim(run, r1, r2);
    Ok(())
}
