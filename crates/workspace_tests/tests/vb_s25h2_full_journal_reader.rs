#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::try_assert_eq;

use std::path::Path;

use vb_core::{RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_storage::recovery::replay::core::{
    load_snapshot, recover_full_journal, recover_snapshot_plus_tail,
};
use vb_storage::recovery::types::{ActionReplayTracker, RecoveryError, RunSnapshot};
use vb_storage::{
    EventSeq, FjallJournal, JournalEvent, KeyspaceProfile,
    codec::encode_record,
    constants::{DIGEST_BYTES, KEYSPACE_RUN_SNAPSHOT, MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES},
    keyspace_options_for,
    records::RecordKind,
};

fn temp_journal() -> Result<(tempfile::TempDir, FjallJournal), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let journal = FjallJournal::open(temp.path(), None)?;
    Ok((temp, journal))
}

fn digest(byte: u8) -> WorkflowDigest {
    WorkflowDigest::from_bytes([byte; DIGEST_BYTES])
}

fn run_accepted(run: RunId, seq: u64) -> JournalEvent {
    JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(seq),
        workflow: digest(0x42),
    }
}

fn step_started(run: RunId, seq: u64, step: u16) -> JournalEvent {
    JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(step),
        attempt: 1,
    }
}

fn step_succeeded(run: RunId, seq: u64, step: u16, output: u16) -> JournalEvent {
    JournalEvent::StepSucceeded {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(step),
        output: SlotIdx::new(output),
    }
}

fn make_snapshot(run: RunId, seq: u64) -> RunSnapshot {
    RunSnapshot {
        run,
        seq: EventSeq::new(seq),
        workflow: digest(0x42),
        slots: vec![0, 1, 2],
        taint: vec![0, 0, 0],
    }
}

fn seed_corrupt_snapshot_record(
    path: &Path,
    run: RunId,
    seq: EventSeq,
    value: Vec<u8>,
) -> Result<(), Box<dyn std::error::Error>> {
    let database = fjall::Database::builder(path).open()?;
    let snapshots = database.keyspace(KEYSPACE_RUN_SNAPSHOT, || {
        keyspace_options_for(KeyspaceProfile::Cold)
    })?;
    let key = vb_storage::keys::run_snapshot_key(run, seq)?;
    snapshots.insert(key.to_vec(), value)?;
    database.persist(fjall::PersistMode::SyncAll)?;
    Ok(())
}

fn write_full_run(
    journal: &FjallJournal,
    run: RunId,
    step_count: u16,
) -> Result<usize, vb_storage::JournalError> {
    journal.append_journaled(&run_accepted(run, 0))?;
    for step in 0..step_count {
        journal.append_journaled(&step_started(
            run,
            1_u64.saturating_add(u64::from(step)),
            step,
        ))?;
    }
    for step in 0..step_count {
        let seq = 1_u64
            .saturating_add(u64::from(step_count))
            .saturating_add(u64::from(step));
        journal.append_journaled(&step_succeeded(run, seq, step, step))?;
    }
    Ok(usize::from(step_count).saturating_mul(2).saturating_add(1))
}

#[test]
fn events_for_run_full_returns_pre_snapshot_events() -> Result<(), Box<dyn std::error::Error>> {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(20_001);
    let total = write_full_run(&journal, run, 5)?;
    try_assert_eq!(total, 11)?;
    journal.put_snapshot(&make_snapshot(run, 5))?;

    let tail = journal.events_for_run(run)?;
    try_assert_eq!(tail.len(), 5, "snapshot+tail must skip pre-snapshot events")?;
    try_assert_eq!(tail.first().map(|e| e.seq().get()), Some(6))?;
    try_assert_eq!(tail.last().map(|e| e.seq().get()), Some(10))?;

    let full = journal.events_for_run_full(run)?;
    try_assert_eq!(
        full.len(),
        total,
        "full-journal reader returns every event from seq 0"
    )?;
    try_assert_eq!(full.first().map(|e| e.seq().get()), Some(0))?;
    try_assert_eq!(full.last().map(|e| e.seq().get()), Some(10))?;
    Ok(())
}

#[test]
fn snapshot_plus_tail_equals_full_journal_event_set() -> Result<(), Box<dyn std::error::Error>> {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(20_002);
    let total = write_full_run(&journal, run, 4)?;
    try_assert_eq!(total, 9)?;
    let snapshot_seq = 4u64;
    journal.put_snapshot(&make_snapshot(run, snapshot_seq))?;

    let full = journal.events_for_run_full(run)?;
    let tail = journal.events_for_run(run)?;
    let pre_snapshot_len = usize::try_from(snapshot_seq)?
        .checked_add(1)
        .ok_or("pre_snapshot_len overflow")?;
    try_assert_eq!(
        tail.len(),
        total
            .checked_sub(pre_snapshot_len)
            .ok_or("tail length underflow")?,
        "tail length must equal total minus pre-snapshot events"
    )?;

    let mut expected_pre = Vec::with_capacity(pre_snapshot_len);
    expected_pre.push(run_accepted(run, 0));
    for step in 0..snapshot_seq {
        expected_pre.push(step_started(
            run,
            1_u64.saturating_add(step),
            u16::try_from(step)?,
        ));
    }
    try_assert_eq!(full.get(..pre_snapshot_len), Some(expected_pre.as_slice()))?;
    try_assert_eq!(full.get(pre_snapshot_len..), Some(tail.as_slice()))?;
    Ok(())
}

#[test]
fn recover_full_journal_includes_pre_snapshot_events() -> Result<(), Box<dyn std::error::Error>> {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(20_003);
    let total = write_full_run(&journal, run, 3)?;
    try_assert_eq!(total, 7)?;
    journal.put_snapshot(&make_snapshot(run, 2))?;

    let mut tracker = ActionReplayTracker::new();
    let replayed = recover_full_journal(&journal, run, &mut tracker, &[], &[])?;
    try_assert_eq!(replayed.len(), total)?;
    match replayed.first() {
        Some(JournalEvent::RunAccepted {
            run: r,
            seq,
            workflow,
        }) => {
            try_assert_eq!(*r, run)?;
            try_assert_eq!(seq.get(), 0)?;
            try_assert_eq!(*workflow, digest(0x42))?;
        }
        other => {
            return Err(format!("first replayed event must be RunAccepted, got {other:?}").into());
        }
    }
    Ok(())
}

#[test]
fn recover_snapshot_plus_tail_returns_only_post_snapshot_events()
-> Result<(), Box<dyn std::error::Error>> {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(20_004);
    let total = write_full_run(&journal, run, 4)?;
    try_assert_eq!(total, 9)?;
    let snapshot_seq = 5u64;
    let snapshot = make_snapshot(run, snapshot_seq);
    journal.put_snapshot(&snapshot)?;

    let tail = journal.events_for_run(run)?;
    let mut tracker = ActionReplayTracker::new();
    let replayed_tail = recover_snapshot_plus_tail(&snapshot, &tail, &mut tracker, &[])?;

    let full = journal.events_for_run_full(run)?;
    let pre_snapshot_len = usize::try_from(snapshot_seq)?
        .checked_add(1)
        .ok_or("pre_snapshot_len overflow")?;
    try_assert_eq!(
        replayed_tail.len(),
        total
            .checked_sub(pre_snapshot_len)
            .ok_or("replayed tail length underflow")?
    )?;
    try_assert_eq!(replayed_tail.len(), tail.len())?;
    try_assert_eq!(full.get(pre_snapshot_len..), Some(replayed_tail.as_slice()))?;
    Ok(())
}

#[test]
fn load_snapshot_returns_missing_snapshot_for_unknown_run_seq()
-> Result<(), Box<dyn std::error::Error>> {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(20_005);
    let result = load_snapshot(&journal, run, EventSeq::new(0));
    match result {
        Err(RecoveryError::MissingSnapshot { run: r, seq }) => {
            try_assert_eq!(r, run)?;
            try_assert_eq!(seq.get(), 0)?;
        }
        Err(other) => return Err(format!("expected MissingSnapshot, got {other:?}").into()),
        Ok(snapshot) => {
            return Err(format!("expected MissingSnapshot, got snapshot {snapshot:?}").into());
        }
    }
    Ok(())
}

#[test]
fn load_snapshot_returns_corrupt_snapshot_for_unreadable_payload()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let run = RunId::new(20_006);
    let snapshot_seq = EventSeq::new(7);
    let invalid_payload = vec![0xFF_u8; 4];
    let value = encode_record(
        MAGIC_SNAPSHOT,
        RecordKind::Snapshot,
        snapshot_seq.get(),
        &invalid_payload,
        MAX_SNAPSHOT_BYTES,
    )?;
    seed_corrupt_snapshot_record(temp.path(), run, snapshot_seq, value)?;
    let journal = FjallJournal::open(temp.path(), None)?;

    let result = load_snapshot(&journal, run, snapshot_seq);
    match result {
        Err(RecoveryError::CorruptSnapshot { run: r, seq }) => {
            try_assert_eq!(r, run)?;
            try_assert_eq!(seq.get(), 7)?;
        }
        Err(other) => return Err(format!("expected CorruptSnapshot, got {other:?}").into()),
        Ok(snapshot) => {
            return Err(format!("expected CorruptSnapshot, got snapshot {snapshot:?}").into());
        }
    }
    Ok(())
}

#[test]
fn missing_snapshot_and_corrupt_snapshot_are_distinct_variants() {
    let run = RunId::new(1);
    let seq = EventSeq::new(0);
    let missing = RecoveryError::MissingSnapshot { run, seq };
    let corrupt = RecoveryError::CorruptSnapshot { run, seq };
    assert_ne!(missing, corrupt);
    assert_eq!(
        RecoveryError::MissingSnapshot { run, seq },
        RecoveryError::MissingSnapshot { run, seq }
    );
    assert_eq!(
        RecoveryError::CorruptSnapshot { run, seq },
        RecoveryError::CorruptSnapshot { run, seq }
    );
}

#[test]
fn load_snapshot_returns_snapshot_when_record_is_present() -> Result<(), Box<dyn std::error::Error>>
{
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(20_007);
    let snapshot = make_snapshot(run, 3);
    journal.put_snapshot(&snapshot)?;
    let loaded = load_snapshot(&journal, run, EventSeq::new(3))?;
    try_assert_eq!(loaded.seq, snapshot.seq)?;
    try_assert_eq!(loaded.run, snapshot.run)?;
    try_assert_eq!(loaded.workflow, snapshot.workflow)?;
    Ok(())
}

#[test]
fn recover_full_journal_rejects_empty_journal() -> Result<(), Box<dyn std::error::Error>> {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(20_008);
    let mut tracker = ActionReplayTracker::new();
    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);
    match result {
        Err(RecoveryError::NoRecoveryData { run: r }) => try_assert_eq!(r, run)?,
        Err(other) => return Err(format!("expected NoRecoveryData, got {other:?}").into()),
        Ok(events) => {
            return Err(format!("expected NoRecoveryData, got {} events", events.len()).into());
        }
    }
    Ok(())
}
