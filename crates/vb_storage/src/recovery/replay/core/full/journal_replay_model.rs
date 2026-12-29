//! Replay the JournalReplay model against the public recovery paths, not the row helpers.
use super::{recover_full_journal, recover_snapshot_plus_tail};
use crate::recovery::types::{ActionReplayTracker, RecoveryError, RunSnapshot};
use crate::{EventSeq, FjallJournal, JournalEvent, RunInputBinding, RunPolicyPin};
use vb_core::{ActionId, CapabilitySet, RunId, RuntimePolicy, StepIdx, WorkflowDigest};

use crate::test_assertions::TestResult as Case;
const ROWS: &str = include_str!("../../../../../tests/fixtures/journal_replay.txt");

#[test]
fn journal_replay_every_tlc_path() -> Case {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let mut seen = std::collections::BTreeSet::new();
    for (index, line) in ROWS.lines().enumerate() {
        let run = RunId::new(u64::try_from(index)?.checked_add(1).ok_or("run overflow")?);
        let [mode, path, policy, abi, expected]: [&str; 5] = line
            .split('|')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| format!("malformed replay: {line}"))?;
        check_condition!(seen.insert((mode, path, policy, abi)), "duplicate {line}");
        let actual = match (mode, policy, abi) {
            ("Full", _, _) => full(&journal, run, path, policy, abi)?,
            ("Tail", "-", "-") => tail(run, path)?,
            _ => return Err(format!("unknown replay: {line}").into()),
        };
        check_assert_eq!(actual, expected, "{line}");
    }
    check_assert_eq!(seen.iter().filter(|case| case.0 == "Full").count(), 24);
    check_assert_eq!(seen.iter().filter(|case| case.0 == "Tail").count(), 43);
    Ok(())
}

fn digest(byte: u8) -> WorkflowDigest {
    WorkflowDigest::from_bytes([byte; 32])
}

fn prefix(run: RunId, path: &str) -> Case<Vec<JournalEvent>> {
    let accepted = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::ZERO,
        workflow: digest(1),
    };
    let policy_pin = match path {
        "Empty" => return Ok(vec![]),
        "Accepted" => return Ok(vec![accepted]),
        "Pinned" => RunPolicyPin::Pinned(digest(2)),
        "Unverified" => RunPolicyPin::Unverified,
        _ => return Err("bad journal prefix".into()),
    };
    let admission = JournalEvent::RunAdmission {
        run,
        seq: EventSeq::new(1),
        artifact_digest: digest(3),
        input_digest: RunInputBinding::LegacyUnbound,
        policy_pin,
        granted_capabilities: CapabilitySet::empty(),
        policy: RuntimePolicy::Strict,
    };
    Ok(vec![accepted, admission])
}

fn full(
    journal: &FjallJournal,
    run: RunId,
    path: &str,
    policy: &str,
    abi: &str,
) -> Case<&'static str> {
    let events = prefix(run, path)?;
    for event in &events {
        journal.append_journaled(event)?;
    }
    let step = StepIdx::new(3);
    let action = ActionId::new(7);
    let policies = match policy {
        "None" => vec![],
        "Match" => vec![(step, digest(2))],
        "Wrong" => vec![(step, digest(4))],
        _ => return Err("bad policy case".into()),
    };
    let actions = match abi {
        "None" => vec![],
        "Required" => vec![(action, digest(5))],
        _ => return Err("bad ABI case".into()),
    };
    match recover_full_journal(
        journal,
        run,
        &mut ActionReplayTracker::new(),
        &actions,
        &policies,
    ) {
        Ok(rows) if rows == events => Ok("Read"),
        Err(RecoveryError::NoRecoveryData { run: found }) if found == run => Ok("Missing"),
        Err(RecoveryError::PolicyDigestMismatch { step: found }) if found == step => Ok("Policy"),
        Err(RecoveryError::ActionAbiMismatch { action_id }) if action_id == action => Ok("Abi"),
        other => Err(format!("unexpected full replay {path}/{policy}/{abi}: {other:?}").into()),
    }
}

fn tail(run: RunId, path: &str) -> Case<&'static str> {
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow: digest(1),
        slots: vec![],
        taint: vec![],
    };
    let mut events = Vec::new();
    for (index, code) in path
        .strip_prefix('-')
        .ok_or("bad tail")?
        .chars()
        .enumerate()
    {
        let (owner, seq) = match code {
            '1'..='4' => (run, u64::from(code.to_digit(10).ok_or("bad sequence")?)),
            'F' => (RunId::ZERO, 2),
            'G' => (RunId::ZERO, 3),
            _ => return Err("unknown tail row".into()),
        };
        events.push(JournalEvent::StepStarted {
            run: owner,
            seq: EventSeq::new(seq),
            step: StepIdx::new(u16::try_from(index)?),
            attempt: 1,
        });
    }
    match recover_snapshot_plus_tail(&snapshot, &events, &mut ActionReplayTracker::new(), &[]) {
        Ok(rows) if rows == events => Ok("Read"),
        Err(RecoveryError::ReplayDivergence {
            step: StepIdx::ZERO,
            ..
        }) => Ok("Diverged"),
        other => Err(format!("unexpected snapshot replay {path}: {other:?}").into()),
    }
}
