//! Replays the TLC rows of specs/tla/StartupDiscovery.tla through the production
//! `try_for_each_startup_run_bounded`. Each row names two runs by one letter each, as the
//! model lists them, then whether the event keyspace starts with a key that names no run.

use std::num::NonZeroUsize;

use vb_core::{CapabilitySet, RunId, RuntimePolicy, SlotIdx, StepIdx, WorkflowDigest, WorkflowId};
use vb_storage::journal::startup_discovery::{StartupDiscoveryError, StartupRunState};
use vb_storage::{
    EventSeq, FjallJournal, JournalError, JournalEvent, RecordKind, RunHeaderRecord,
    RunInputBinding, RunPolicyPin,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const FIXTURE: &str = include_str!("fixtures/startup_discovery.txt");
const BYTE_LIMIT: usize = 1 << 20;
const MAX_ROWS: usize = 6;

fn digest() -> WorkflowDigest {
    WorkflowDigest::from_bytes([7; 32])
}

fn header(id: u64) -> RunHeaderRecord {
    RunHeaderRecord {
        run: RunId::new(id),
        workflow_id: WorkflowId::new(1),
        compiled_digest: digest(),
        status: 0,
        accepted_at_ms: 0,
    }
}

fn accepted(id: u64) -> JournalEvent {
    JournalEvent::RunAccepted {
        run: RunId::new(id),
        seq: EventSeq::ZERO,
        workflow: digest(),
    }
}

fn admission(id: u64) -> JournalEvent {
    JournalEvent::RunAdmission {
        run: RunId::new(id),
        seq: EventSeq::new(1),
        artifact_digest: digest(),
        input_digest: RunInputBinding::Digest(digest()),
        policy_pin: RunPolicyPin::Pinned(digest()),
        granted_capabilities: CapabilitySet::empty(),
        policy: RuntimePolicy::Strict,
    }
}

fn failed_with_checkpoint(id: u64) -> [JournalEvent; 2] {
    let run = RunId::new(id);
    let payload = vec![1, 2, 3];
    [
        JournalEvent::RunFailedEvent {
            run,
            seq: EventSeq::new(2),
            attempt: 1,
        },
        JournalEvent::RetryCheckpoint {
            run,
            seq: EventSeq::new(3),
            attempt: 2,
            step: StepIdx::ZERO,
            payload_digest: blake3::hash(&payload).into(),
            payload,
        },
    ]
}

fn step(id: u64, seq: u64, attempt: u16) -> JournalEvent {
    JournalEvent::StepStarted {
        run: RunId::new(id),
        seq: EventSeq::new(seq),
        step: StepIdx::ZERO,
        attempt,
    }
}

/// Accept, admission and `steps` started steps, with a header.
fn build_live(journal: &FjallJournal, id: u64, steps: u64) -> TestResult {
    journal.put_run_header(&header(id))?;
    journal.append_strict(&accepted(id))?;
    journal.append_strict(&admission(id))?;
    for seq in 2..steps.checked_add(2).ok_or("step sequence overflow")? {
        journal.append_strict(&step(id, seq, 1))?;
    }
    Ok(())
}

fn finish(journal: &FjallJournal, id: u64, seq: u64) -> TestResult {
    journal.append_strict(&JournalEvent::RunFinished {
        run: RunId::new(id),
        seq: EventSeq::new(seq),
        result: SlotIdx::new(0),
        attempt: 1,
    })?;
    Ok(())
}

fn damage(journal: &FjallJournal, id: u64) -> TestResult {
    let (run, seq) = (RunId::new(id), EventSeq::new(1));
    journal.inject_raw_event(run, seq, RecordKind::RunAdmission, &[0; 8])?;
    Ok(())
}

fn build_run(journal: &FjallJournal, id: u64, kind: char) -> TestResult {
    match kind {
        'H' => journal.put_run_header(&header(id))?,
        'A' => journal.append_strict(&accepted(id))?,
        'E' => {
            journal.append_strict(&accepted(id))?;
            journal.append_strict(&admission(id))?;
        }
        'L' => build_live(journal, id, 0)?,
        'B' => build_live(journal, id, 4)?,
        'F' => {
            build_live(journal, id, 0)?;
            finish(journal, id, 2)?;
        }
        'G' => {
            build_live(journal, id, 4)?;
            finish(journal, id, 6)?;
        }
        'R' | 'N' => {
            build_live(journal, id, 0)?;
            for event in failed_with_checkpoint(id) {
                journal.append_strict(&event)?;
            }
            if kind == 'N' {
                journal.append_strict(&step(id, 4, 2))?;
            }
        }
        'D' | 'X' => {
            build_live(journal, id, 0)?;
            damage(journal, id)?;
            if kind == 'X' {
                finish(journal, id, 2)?;
            }
        }
        other => return Err(format!("unknown run kind {other:?} in fixture").into()),
    }
    Ok(())
}

/// Writes an event row whose key names no run and sorts before every other row.
fn write_key_without_run(path: &std::path::Path) -> TestResult {
    let database = fjall::Database::builder(path).open()?;
    let events = database.keyspace(
        vb_storage::constants::KEYSPACE_RUN_EVENT,
        fjall::KeyspaceCreateOptions::default,
    )?;
    events.insert([0_u8], [0_u8])?;
    database.persist(fjall::PersistMode::SyncAll)?;
    Ok(())
}

fn letter(state: &StartupRunState) -> char {
    match state {
        StartupRunState::Damaged(_) => 'D',
        StartupRunState::Over => 'O',
        StartupRunState::TooLarge { .. } => 'B',
        StartupRunState::NeverAdmitted => 'N',
        StartupRunState::Live => 'L',
    }
}

fn replay_row(kinds: &str, bad_key: &str, reported: &str, end: &str) -> TestResult {
    let dir = tempfile::tempdir()?;
    {
        let journal = FjallJournal::open(dir.path(), None)?;
        for (id, kind) in (1..).zip(kinds.chars()) {
            build_run(&journal, id, kind)?;
        }
    }
    if bad_key == "1" {
        write_key_without_run(dir.path())?;
    }
    let journal = FjallJournal::open(dir.path(), None)?;
    let mut seen = vec!['-'; 2];
    let result = journal.try_for_each_startup_run_bounded(
        NonZeroUsize::new(MAX_ROWS).ok_or("row limit must be nonzero")?,
        NonZeroUsize::new(BYTE_LIMIT).ok_or("byte limit must be nonzero")?,
        |found| {
            let index = found
                .run
                .get()
                .checked_sub(1)
                .ok_or_else(|| std::io::Error::other("unexpected zero run ID"))?;
            let place = usize::try_from(index).unwrap_or(usize::MAX);
            if let Some(slot) = seen.get_mut(place) {
                *slot = letter(&found.state);
            }
            Ok::<(), std::io::Error>(())
        },
    );
    let actual_end = match result {
        Ok(()) => "K",
        Err(StartupDiscoveryError::Storage(JournalError::MalformedKeyspaceRow { .. })) => "S",
        Err(other) => return Err(format!("{kinds}: unexpected error {other}").into()),
    };
    let seen: String = seen.into_iter().collect();
    if (seen.as_str(), actual_end) != (reported, end) {
        return Err(
            format!("{kinds}|{bad_key}: {seen}|{actual_end}, TLC says {reported}|{end}").into(),
        );
    }
    Ok(())
}

#[test]
fn startup_discovery_matches_every_tlc_row() -> TestResult {
    let mut rows = 0usize;
    for line in FIXTURE.lines() {
        let fields: Vec<&str> = line.split('|').collect();
        let [kinds, bad_key, reported, end] = fields.as_slice() else {
            return Err(format!("malformed fixture row {line:?}").into());
        };
        replay_row(kinds, bad_key, reported, end)?;
        rows = rows.checked_add(1).ok_or("row count overflow")?;
    }
    if rows != 242 {
        return Err(format!("fixture must hold all 242 TLC rows, found {rows}").into());
    }
    Ok(())
}

#[path = "startup_discovery_replay/expiration.rs"]
mod expiration;

#[path = "startup_discovery_replay/attempt.rs"]
mod attempt;
