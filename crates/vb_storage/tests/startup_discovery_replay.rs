//! Replays the TLC rows of specs/tla/StartupDiscovery.tla through the production
//! `try_for_each_startup_run_bounded`. Each row names one run per character: H header only,
//! A accept only, L live, F finished, E event rows without a header,
//! R failed with its retry checkpoint, N the same run once the next attempt has started.

use std::num::NonZeroUsize;

use vb_core::{CapabilitySet, RunId, RuntimePolicy, SlotIdx, StepIdx, WorkflowDigest, WorkflowId};
use vb_storage::journal::startup_discovery::StartupDiscoveryError;
use vb_storage::{
    EventSeq, FjallJournal, JournalError, JournalEvent, RunHeaderRecord, RunInputBinding,
    RunPolicyPin,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const FIXTURE: &str = include_str!("fixtures/startup_discovery.txt");
const BYTE_LIMIT: usize = 1 << 20;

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

fn finished(id: u64) -> JournalEvent {
    JournalEvent::RunFinished {
        run: RunId::new(id),
        seq: EventSeq::new(2),
        result: SlotIdx::new(0),
        attempt: 1,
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

fn build_run(journal: &FjallJournal, id: u64, kind: char) -> TestResult {
    match kind {
        'H' => journal.put_run_header(&header(id))?,
        'A' => journal.append_strict(&accepted(id))?,
        'L' => {
            journal.put_run_header(&header(id))?;
            journal.append_strict(&accepted(id))?;
            journal.append_strict(&admission(id))?;
        }
        'F' => {
            journal.put_run_header(&header(id))?;
            journal.append_strict(&accepted(id))?;
            journal.append_strict(&admission(id))?;
            journal.append_strict(&finished(id))?;
        }
        'R' | 'N' => {
            build_run(journal, id, 'L')?;
            for event in failed_with_checkpoint(id) {
                journal.append_strict(&event)?;
            }
            if kind == 'N' {
                journal.append_strict(&JournalEvent::StepStarted {
                    run: RunId::new(id),
                    seq: EventSeq::new(4),
                    step: StepIdx::ZERO,
                    attempt: 2,
                })?;
            }
        }
        'E' => {
            journal.append_strict(&accepted(id))?;
            journal.append_strict(&admission(id))?;
        }
        other => return Err(format!("unknown run kind {other:?} in fixture").into()),
    }
    Ok(())
}

fn replay_row(kinds: &str, max_rows: usize, visited_bits: &str, outcome: &str) -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    for (index, kind) in kinds.chars().enumerate() {
        build_run(&journal, u64::try_from(index)? + 1, kind)?;
    }
    let mut visited = Vec::new();
    let result = journal.try_for_each_startup_run_bounded(
        NonZeroUsize::new(max_rows).ok_or("row limit must be nonzero")?,
        NonZeroUsize::new(BYTE_LIMIT).ok_or("byte limit must be nonzero")?,
        |run| {
            visited.push(run.get());
            Ok::<(), JournalError>(())
        },
    );
    let actual = match result {
        Ok(()) => "K",
        Err(StartupDiscoveryError::RowLimitExceeded { limit }) if limit == max_rows => "R",
        Err(other) => return Err(format!("{kinds}: unexpected error {other}").into()),
    };
    if actual != outcome {
        return Err(format!("{kinds}|{max_rows}: outcome {actual}, TLC says {outcome}").into());
    }
    let expected: Vec<u64> = visited_bits
        .chars()
        .enumerate()
        .filter(|(_, bit)| *bit == '1')
        .map(|(index, _)| u64::try_from(index).map(|i| i + 1))
        .collect::<Result<_, _>>()?;
    if visited != expected {
        return Err(
            format!("{kinds}|{max_rows}: visited {visited:?}, TLC says {expected:?}").into(),
        );
    }
    Ok(())
}

#[test]
fn startup_discovery_matches_every_tlc_row() -> TestResult {
    let mut rows = 0usize;
    for line in FIXTURE.lines() {
        let fields: Vec<&str> = line.split('|').collect();
        let [kinds, max_rows, visited, outcome] = fields.as_slice() else {
            return Err(format!("malformed fixture row {line:?}").into());
        };
        replay_row(kinds, max_rows.parse()?, visited, outcome)?;
        rows = rows.checked_add(1).ok_or("row count overflow")?;
    }
    if rows != 343 {
        return Err(format!("fixture must hold all 343 TLC rows, found {rows}").into());
    }
    Ok(())
}
