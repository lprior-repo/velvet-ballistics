#![forbid(unsafe_code)]

#[cfg(test)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;

use vb_core::ids::{RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::workflow::LifecycleState;
use vb_storage::FjallJournal;
use vb_storage::JournalEvent;
use vb_storage::records::RecordKind;
use vb_storage::types::EventSeq;

#[path = "support/answer_refusals.rs"]
mod answer_refusals;
#[path = "support/answer_authority.rs"]
mod authority;
use authority::{ANSWER_SLOT, BOUNDARY, artifact};

use velvet_ballistics::lifecycle::AnswerValue;
use velvet_ballistics::lifecycle::test_helpers::create_run_header;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn temp_journal() -> TestResult<(tempfile::TempDir, FjallJournal)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/lifecycle-integration-tmp");
    std::fs::create_dir_all(&root)?;
    let dir = tempfile::Builder::new()
        .prefix("vb-lifecycle-")
        .tempdir_in(root)?;
    let journal = FjallJournal::open(dir.path(), None)?;
    Ok((dir, journal))
}

fn write_run_accepted(journal: &FjallJournal, run: RunId) -> TestResult {
    let event = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::ZERO,
        workflow: WorkflowDigest::from_bytes([0x42u8; 32]),
    };
    journal.append_journaled(&event)?;
    Ok(())
}

fn write_waiting_answer(
    journal: &FjallJournal,
    run: RunId,
) -> TestResult<vb_storage::AcceptedArtifact> {
    let compiled = artifact()?;
    journal.append_strict_batch(&authority::history(run, &compiled))?;
    Ok(compiled)
}

fn write_cancelled(journal: &FjallJournal, run: RunId) -> TestResult {
    let event0 = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::ZERO,
        workflow: WorkflowDigest::from_bytes([0x42u8; 32]),
    };
    journal.append_journaled(&event0)?;
    let event1 = JournalEvent::RunCancelled {
        run,
        seq: EventSeq::new(1),
        attempt: 1,
        reason: None,
    };
    journal.append_journaled(&event1)?;
    Ok(())
}

fn write_failed(journal: &FjallJournal, run: RunId) -> TestResult {
    let event0 = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::ZERO,
        workflow: WorkflowDigest::from_bytes([0x42u8; 32]),
    };
    journal.append_journaled(&event0)?;
    let event1 = JournalEvent::RunFailedEvent {
        run,
        seq: EventSeq::new(1),
        attempt: 1,
    };
    journal.append_journaled(&event1)?;
    Ok(())
}

fn write_completed(journal: &FjallJournal, run: RunId) -> TestResult {
    let event0 = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::ZERO,
        workflow: WorkflowDigest::from_bytes([0x42u8; 32]),
    };
    journal.append_journaled(&event0)?;
    let event1 = JournalEvent::RunFinished {
        run,
        seq: EventSeq::new(1),
        result: SlotIdx::ZERO,
        attempt: 1,
    };
    journal.append_journaled(&event1)?;
    Ok(())
}

#[test]
fn cancel_succeeds_when_bead_is_active() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(1);
    create_run_header(&journal, run)?;

    write_run_accepted(&journal, run)?;

    let result = velvet_ballistics::lifecycle::cancel(run, &journal);
    check_condition!(
        result.is_ok(),
        "cancel from Active state must succeed: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        2,
        "cancel must append exactly 1 event (setup + cancel)"
    );
    let event = events.get(1).ok_or("expected journal event at index 1")?;
    check_condition!(
        matches!(event, vb_storage::JournalEvent::RunCancelled { run: r, .. } if *r == run),
        "journal event must be RunCancelled: {:?}",
        event
    );

    let states = velvet_ballistics::lifecycle::replay(&journal)?;
    let run_state = states
        .iter()
        .find(|s| s.run_id == run)
        .ok_or_else(|| format!("replay must return state for run {run:?}"))?;
    check_assert_eq!(
        run_state.lifecycle,
        LifecycleState::Cancelled,
        "state must transition to Cancelled after cancel"
    );
    Ok(())
}

#[test]
fn cancel_succeeds_when_bead_is_waiting_answer() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(2);
    create_run_header(&journal, run)?;

    write_waiting_answer(&journal, run)?;

    let result = velvet_ballistics::lifecycle::cancel(run, &journal);
    check_condition!(
        result.is_ok(),
        "cancel from WaitingAnswer state must succeed: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        4,
        "cancel must append exactly 1 event (setup + AskScheduled + cancel)"
    );
    let event = events.last().ok_or("missing cancellation")?;
    check_condition!(
        matches!(event, vb_storage::JournalEvent::RunCancelled { run: r, .. } if *r == run),
        "journal event must be RunCancelled: {:?}",
        event
    );

    let states = velvet_ballistics::lifecycle::replay(&journal)?;
    let run_state = states
        .iter()
        .find(|s| s.run_id == run)
        .ok_or_else(|| format!("replay must return state for run {run:?}"))?;
    check_assert_eq!(
        run_state.lifecycle,
        LifecycleState::Cancelled,
        "state must transition to Cancelled after cancel from WaitingAnswer"
    );
    Ok(())
}

#[test]
fn resume_refuses_when_bead_is_cancelled() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(3);
    create_run_header(&journal, run)?;

    write_cancelled(&journal, run)?;

    let result = velvet_ballistics::lifecycle::resume(run, &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleStaleRequest { .. })
        ),
        "resume from Cancelled state must be refused as stale: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        2,
        "a refused resume must append nothing (setup + cancel only)"
    );

    let states = velvet_ballistics::lifecycle::replay(&journal)?;
    let run_state = states
        .iter()
        .find(|s| s.run_id == run)
        .ok_or_else(|| format!("replay must return state for run {run:?}"))?;
    check_assert_eq!(
        run_state.lifecycle,
        LifecycleState::Cancelled,
        "state must stay Cancelled after a refused resume"
    );
    Ok(())
}

#[test]
fn journal_lifecycle_replays_every_tlc_row() -> TestResult {
    let mut seen = std::collections::BTreeSet::new();
    let fixture = include_str!("../../vb_runtime/tests/fixtures/control_inventory.tsv");
    for row in fixture.lines().filter(|row| row.starts_with("Journal\t")) {
        let mut fields = row.split('\t');
        let [
            Some("Journal"),
            Some("Lifecycle"),
            Some(before),
            Some(op),
            Some(outcome),
            Some(after),
            None,
        ] = std::array::from_fn(|_| fields.next())
        else {
            return Err(format!("invalid lifecycle case {row}").into());
        };
        check_condition!(seen.insert((before, op)), "duplicate {row}");
        replay_journal_case(before, op, outcome, after, false)?;
        if before != "Pending" {
            replay_journal_case(before, op, outcome, after, true)?;
        }
    }
    check_assert_eq!(seen.len(), 24);
    answer_refusals::replay(fixture)?;
    Ok(())
}

fn lifecycle_snapshot(run: RunId, seq: EventSeq) -> vb_storage::RunSnapshot {
    vb_storage::RunSnapshot {
        run,
        seq,
        workflow: WorkflowDigest::from_bytes([0x42; 32]),
        slots: Vec::new(),
        taint: Vec::new(),
    }
}

fn replay_journal_case(
    before: &str,
    op: &str,
    outcome: &str,
    after: &str,
    snapshot: bool,
) -> TestResult {
    use velvet_ballistics::lifecycle::{JournalCommand, replay};
    let (dir, journal) = temp_journal()?;
    let run = RunId::new(3);
    create_run_header(&journal, run)?;
    let compiled = artifact()?;
    match before {
        "Pending" => (),
        "Active" => write_run_accepted(&journal, run)?,
        "WaitingAnswer" => journal.append_strict_batch(&authority::history(run, &compiled))?,
        "Cancelled" => write_cancelled(&journal, run)?,
        "Failed" => write_failed(&journal, run)?,
        "Completed" => write_completed(&journal, run)?,
        _ => return Err(format!("unknown journal state {before}").into()),
    }
    let mut expected = journal.events_for_run_full(run)?;
    if snapshot {
        let last = expected.last().ok_or("empty snapshot fixture")?;
        journal.put_snapshot(&lifecycle_snapshot(run, last.seq()))?;
        check_condition!(journal.events_for_run(run)?.is_empty());
    }
    let states = replay(&journal)?;
    let [initial] = states.as_slice() else {
        return Err("expected one run".into());
    };
    check_assert_eq!(format!("{:?}", initial.lifecycle), before);
    let command = match op {
        "Cancel" => JournalCommand::Cancel,
        "Resume" => JournalCommand::Resume,
        "Retry" => JournalCommand::Retry,
        "Answer" => JournalCommand::Answer {
            artifact: &compiled,
            boundary_seq: BOUNDARY,
            value: AnswerValue::I64(-42),
        },
        _ => return Err(format!("unknown journal operation {op}").into()),
    };
    let now = vb_core::UtcTimestamp::from_timestamp(123, 456).ok_or("invalid clock input")?;
    if !snapshot && before != "Pending" {
        let fixture = include_str!("../../vb_runtime/tests/fixtures/control_inventory.tsv");
        for reason in ["ForeignRun", "SequenceGap"] {
            let row = format!("HistoryGuard\t{reason}\t{before}\t{op}\tReplayCorruption\t{before}");
            check_condition!(fixture.lines().any(|line| line == row), "missing {row}");
            let mut corrupt = expected.clone();
            let Some(JournalEvent::RunAccepted { run: id, seq, .. }) = corrupt.first_mut() else {
                return Err("missing initial admission".into());
            };
            if reason == "ForeignRun" {
                *id = RunId::new(99);
            } else {
                *seq = EventSeq::new(1);
            }
            let mut offered = false;
            let result = command.execute(run, &corrupt, now, |event| {
                offered = true;
                journal.append_strict(event)
            });
            check_condition!(
                matches!(result, Err(vb_core::errors::CoreError::ReplayCorruption {
                bead_id: Some(id), timestamp, ..
            }) if id == run && timestamp == now),
                "{row}: {result:?}"
            );
            check_condition!(!offered, "{row}");
            check_assert_eq!(journal.lifecycle_events(run)?, expected, "{row}");
        }
    }
    let result = command.apply_with_clock(run, &journal, || now);
    check_journal_outcome(result, &mut expected, run, now, op, outcome)?;
    check_assert_eq!(journal.events_for_run_full(run)?, expected, "{before}/{op}");
    drop(journal);
    let reopened = FjallJournal::open(dir.path(), None)?;
    check_assert_eq!(
        reopened.events_for_run_full(run)?,
        expected,
        "{before}/{op}"
    );
    let states = replay(&reopened)?;
    let [restored] = states.as_slice() else {
        return Err("lost run on reopen".into());
    };
    check_assert_eq!(restored.run_id, run);
    check_assert_eq!(format!("{:?}", restored.lifecycle), after, "{before}/{op}");
    Ok(())
}

fn check_journal_outcome(
    result: velvet_ballistics::lifecycle::LifecycleResult<()>,
    expected: &mut Vec<JournalEvent>,
    run: RunId,
    now: vb_core::UtcTimestamp,
    op: &str,
    outcome: &str,
) -> TestResult {
    use vb_core::errors::CoreError;
    let seq = EventSeq::new(u64::try_from(expected.len())?);
    match (outcome, result) {
        ("AppendRunCancelled", Ok(())) => expected.push(JournalEvent::RunCancelled {
            run,
            seq,
            attempt: 1,
            reason: None,
        }),
        ("AppendRunResumed", Ok(())) => expected.push(JournalEvent::RunResumed {
            run,
            seq,
            timestamp: now,
        }),
        ("AppendRunRetried", Ok(())) => expected.push(JournalEvent::RunRetried {
            run,
            seq,
            timestamp: now,
        }),
        ("AppendRunAnswered", Ok(())) => expected.push(JournalEvent::RunAnswered {
            run,
            seq,
            timestamp: now,
            slot_idx: ANSWER_SLOT,
            answer: vb_core::ConstValue::I64(-42),
        }),
        (
            "Duplicate",
            Err(CoreError::LifecycleDuplicateRequest {
                command: Some(name),
                timestamp,
                bead_id: Some(id),
                ..
            }),
        )
        | (
            "Invalid",
            Err(CoreError::LifecycleInvalidTransition {
                command: Some(name),
                timestamp,
                bead_id: Some(id),
                ..
            }),
        )
        | (
            "Stale",
            Err(CoreError::LifecycleStaleRequest {
                command: Some(name),
                timestamp,
                bead_id: Some(id),
                ..
            }),
        ) if timestamp == now && id == run && name == op.to_ascii_lowercase() => (),
        (_, actual) => return Err(format!("{op}: expected {outcome}, got {actual:?}").into()),
    }
    Ok(())
}

#[test]
fn journal_lifecycle_refuses_snapshot_without_its_history() -> TestResult {
    use velvet_ballistics::lifecycle::{cancel, replay};
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(3);
    create_run_header(&journal, run)?;
    write_run_accepted(&journal, run)?;
    journal.put_snapshot(&lifecycle_snapshot(run, EventSeq::new(1)))?;
    let before = journal.events_for_run_full(run)?;
    check_condition!(matches!(
        cancel(run, &journal),
        Err(vb_core::errors::CoreError::ReplayCorruption { .. })
    ));
    check_condition!(matches!(
        replay(&journal),
        Err(vb_core::errors::CoreError::ReplayCorruption { .. })
    ));
    check_assert_eq!(journal.events_for_run_full(run)?, before);
    Ok(())
}

#[test]
fn retry_succeeds_when_bead_is_failed() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(4);
    create_run_header(&journal, run)?;

    write_failed(&journal, run)?;

    let result = velvet_ballistics::lifecycle::retry(run, &journal);
    check_condition!(
        result.is_ok(),
        "retry from Failed state must succeed: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        3,
        "retry must append exactly 1 event (setup + Failed + retry)"
    );
    let event = events.get(2).ok_or("expected journal event at index 2")?;
    check_condition!(
        matches!(event, vb_storage::JournalEvent::RunRetried { run: r, .. } if *r == run),
        "journal event must be RunRetried: {:?}",
        event
    );

    let states = velvet_ballistics::lifecycle::replay(&journal)?;
    let run_state = states
        .iter()
        .find(|s| s.run_id == run)
        .ok_or_else(|| format!("replay must return state for run {run:?}"))?;
    check_assert_eq!(
        run_state.lifecycle,
        LifecycleState::Active,
        "state must transition to Active after retry"
    );
    Ok(())
}

#[test]
fn journal_lifecycle_round_trips_typed_values() -> TestResult {
    use vb_core::{ConstValue, FiniteF64};
    let (dir, journal) = temp_journal()?;
    let float = FiniteF64::new(-4.25)?;
    let cases = [
        (AnswerValue::Null, ConstValue::Null),
        (AnswerValue::Bool(false), ConstValue::Bool(false)),
        (AnswerValue::Bool(true), ConstValue::Bool(true)),
        (AnswerValue::I64(i64::MIN), ConstValue::I64(i64::MIN)),
        (AnswerValue::I64(i64::MAX), ConstValue::I64(i64::MAX)),
        (AnswerValue::F64(float), ConstValue::F64(float)),
    ];
    for (id, (answer, _)) in (1_u64..).zip(cases) {
        let run = RunId::new(id);
        let compiled = write_waiting_answer(&journal, run)?;
        velvet_ballistics::lifecycle::answer(run, &compiled, BOUNDARY, answer, &journal)?;
    }
    drop(journal);
    let reopened = FjallJournal::open(dir.path(), None)?;
    for (id, (_, value)) in (1_u64..).zip(cases) {
        let run = RunId::new(id);
        let rows = reopened.lifecycle_events(run)?;
        check_condition!(matches!(rows.as_slice(), [JournalEvent::RunAccepted { .. },
            JournalEvent::RunAdmission { .. }, JournalEvent::AskScheduledEvent { .. },
            JournalEvent::RunAnswered { run: target, answer, seq, slot_idx: ANSWER_SLOT, .. }]
            if *target == run && *answer == value && *seq == EventSeq::new(3)));
    }
    Ok(())
}

#[test]
fn answer_succeeds_when_bead_is_waiting_answer() -> TestResult {
    let (dir, journal) = temp_journal()?;
    let run = RunId::new(5);
    let answer_content = AnswerValue::I64(42);
    create_run_header(&journal, run)?;

    let compiled = write_waiting_answer(&journal, run)?;

    let result =
        velvet_ballistics::lifecycle::answer(run, &compiled, BOUNDARY, answer_content, &journal);
    check_condition!(
        result.is_ok(),
        "answer from WaitingAnswer state must succeed: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        4,
        "answer must append exactly 1 event (setup + AskScheduled + answer)"
    );
    let event = events.last().ok_or("missing answer")?;
    check_condition!(
        matches!(event, vb_storage::JournalEvent::RunAnswered { run: r, answer: vb_core::ConstValue::I64(42), .. } if *r == run),
        "journal event must be RunAnswered: {:?}",
        event
    );

    let states = velvet_ballistics::lifecycle::replay(&journal)?;
    let run_state = states
        .iter()
        .find(|s| s.run_id == run)
        .ok_or_else(|| format!("replay must return state for run {run:?}"))?;
    check_assert_eq!(
        run_state.lifecycle,
        LifecycleState::Active,
        "an answer resolves an Ask, not the downstream Finish"
    );
    drop(journal);
    let journal = FjallJournal::open(dir.path(), None)?;
    check_assert_eq!(journal.events_for_run_full(run)?, events);
    check_condition!(!velvet_ballistics::lifecycle::run_is_over(&events));
    check_condition!(matches!(
        velvet_ballistics::lifecycle::resume(run, &journal),
        Err(vb_core::errors::CoreError::LifecycleDuplicateRequest {
            command: Some("resume"),
            ..
        })
    ));
    check_assert_eq!(journal.events_for_run_full(run)?, events);
    velvet_ballistics::lifecycle::cancel(run, &journal)?;
    let cancelled = journal.events_for_run_full(run)?;
    check_assert_eq!(cancelled.get(..4), Some(events.as_slice()));
    check_condition!(
        matches!(cancelled.get(4..), Some([JournalEvent::RunCancelled {
        seq, attempt: 1, ..
    }]) if *seq == EventSeq::new(4))
    );
    check_condition!(velvet_ballistics::lifecycle::run_is_over(&cancelled));
    Ok(())
}

#[test]
fn cancel_returns_duplicate_request_when_called_twice() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(30);
    create_run_header(&journal, run)?;

    write_run_accepted(&journal, run)?;

    let first = velvet_ballistics::lifecycle::cancel(run, &journal);
    check_condition!(first.is_ok(), "first cancel must succeed: {first:?}");

    let second = velvet_ballistics::lifecycle::cancel(run, &journal);
    check_condition!(
        matches!(
            second,
            Err(vb_core::errors::CoreError::LifecycleDuplicateRequest { .. })
        ),
        "duplicate cancel must return DuplicateRequest: {second:?}"
    );

    let events = journal.events_for_run(run)?;
    let cancel_count = events
        .iter()
        .filter(|e| matches!(e, vb_storage::JournalEvent::RunCancelled { .. }))
        .count();
    check_assert_eq!(
        cancel_count,
        1,
        "journal must have exactly 1 cancel event, not double-written"
    );
    Ok(())
}

#[test]
fn resume_of_a_cancelled_run_is_refused_on_every_call() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(31);
    create_run_header(&journal, run)?;

    write_cancelled(&journal, run)?;

    for attempt in 0..2 {
        let result = velvet_ballistics::lifecycle::resume(run, &journal);
        check_condition!(
            matches!(
                result,
                Err(vb_core::errors::CoreError::LifecycleStaleRequest { .. })
            ),
            "resume {attempt} of a cancelled run must be refused: {result:?}"
        );
        let events = journal.events_for_run(run)?;
        check_assert_eq!(
            events.len(),
            2,
            "a refused resume must not write to the journal"
        );
    }
    Ok(())
}

#[test]
fn retry_returns_duplicate_request_when_called_twice() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(32);
    create_run_header(&journal, run)?;

    write_failed(&journal, run)?;

    let first = velvet_ballistics::lifecycle::retry(run, &journal);
    check_condition!(first.is_ok(), "first retry must succeed: {first:?}");

    let events_after_first = journal.events_for_run(run)?;
    check_assert_eq!(
        events_after_first.len(),
        3,
        "first retry must append exactly 1 event (setup + Failed + retry)"
    );

    let second = velvet_ballistics::lifecycle::retry(run, &journal);
    check_condition!(
        matches!(
            second,
            Err(vb_core::errors::CoreError::LifecycleDuplicateRequest { .. })
        ),
        "duplicate retry must return DuplicateRequest: {second:?}"
    );

    let events_after_second = journal.events_for_run(run)?;
    check_assert_eq!(
        events_after_second.len(),
        3,
        "duplicate retry must not double-write journal"
    );
    Ok(())
}

#[test]
fn answer_returns_duplicate_request_when_called_twice() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(33);
    create_run_header(&journal, run)?;

    let compiled = write_waiting_answer(&journal, run)?;

    let first = velvet_ballistics::lifecycle::answer(
        run,
        &compiled,
        BOUNDARY,
        AnswerValue::Bool(false),
        &journal,
    );
    check_condition!(first.is_ok(), "first answer must succeed: {first:?}");

    let events_after_first = journal.events_for_run(run)?;
    check_assert_eq!(
        events_after_first.len(),
        4,
        "first answer must append exactly 1 event (setup + AskScheduled + answer)"
    );

    let second = velvet_ballistics::lifecycle::answer(
        run,
        &compiled,
        BOUNDARY,
        AnswerValue::Bool(true),
        &journal,
    );
    check_condition!(
        matches!(
            second,
            Err(vb_core::errors::CoreError::LifecycleDuplicateRequest { .. })
        ),
        "duplicate answer must return DuplicateRequest: {second:?}"
    );

    let events_after_second = journal.events_for_run(run)?;
    check_assert_eq!(
        events_after_second.len(),
        4,
        "duplicate answer must not double-write journal"
    );
    check_assert_eq!(events_after_second, events_after_first);
    let stale = velvet_ballistics::lifecycle::answer(
        run,
        &compiled,
        EventSeq::new(1),
        AnswerValue::Bool(false),
        &journal,
    );
    check_condition!(matches!(
        stale,
        Err(vb_core::errors::CoreError::LifecycleStaleRequest {
            command: Some("answer"),
            ..
        })
    ));
    check_assert_eq!(journal.events_for_run_full(run)?, events_after_first);
    Ok(())
}

#[test]
fn cancel_returns_stale_request_when_state_already_advanced() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(40);
    create_run_header(&journal, run)?;

    write_completed(&journal, run)?;

    let result = velvet_ballistics::lifecycle::cancel(run, &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleStaleRequest { .. })
        ),
        "stale cancel must return StaleRequest: {result:?}"
    );
    Ok(())
}

#[test]
fn resume_returns_stale_request_when_not_in_cancelled_state() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(41);
    create_run_header(&journal, run)?;

    write_completed(&journal, run)?;

    let result = velvet_ballistics::lifecycle::resume(run, &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleStaleRequest { .. })
        ),
        "stale resume must return StaleRequest: {result:?}"
    );
    Ok(())
}

#[test]
fn retry_returns_stale_request_when_not_in_failed_state() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(42);
    create_run_header(&journal, run)?;

    write_completed(&journal, run)?;

    let result = velvet_ballistics::lifecycle::retry(run, &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleStaleRequest { .. })
        ),
        "stale retry must return StaleRequest: {result:?}"
    );
    Ok(())
}

#[test]
fn answer_returns_stale_request_when_not_in_waiting_answer_state() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(43);
    create_run_header(&journal, run)?;

    write_run_accepted(&journal, run)?;

    let result = velvet_ballistics::lifecycle::answer(
        run,
        &artifact()?,
        BOUNDARY,
        AnswerValue::Null,
        &journal,
    );
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleStaleRequest { .. })
        ),
        "stale answer must return StaleRequest: {result:?}"
    );
    Ok(())
}

#[test]
fn replay_from_empty_journal_produces_valid_initial_state() -> TestResult {
    let (_dir, journal) = temp_journal()?;

    let result = velvet_ballistics::lifecycle::replay(&journal);
    check_condition!(
        result.is_ok(),
        "replay from empty journal must succeed: {result:?}"
    );

    let states = result?;
    check_condition!(states.is_empty());
    Ok(())
}

#[test]
fn replay_full_journal_reconstructs_bit_identical_state() -> TestResult {
    let (dir, journal) = temp_journal()?;
    let run = RunId::new(50);
    create_run_header(&journal, run)?;

    write_run_accepted(&journal, run)?;
    velvet_ballistics::lifecycle::cancel(run, &journal)?;

    let pre_crash_states = velvet_ballistics::lifecycle::replay(&journal)?;
    let pre_crash_run_state = pre_crash_states
        .iter()
        .find(|s| s.run_id == run)
        .ok_or("run must exist in pre-crash state")?;

    check_assert_eq!(
        pre_crash_run_state.lifecycle,
        LifecycleState::Cancelled,
        "pre-crash state must be Cancelled"
    );

    drop(journal);
    let reopened = FjallJournal::open(dir.path(), None)?;
    let post_crash_states = velvet_ballistics::lifecycle::replay(&reopened)?;
    let post_crash_run_state = post_crash_states
        .iter()
        .find(|s| s.run_id == run)
        .ok_or("run must exist in post-crash state")?;

    check_assert_eq!(
        post_crash_run_state.lifecycle,
        pre_crash_run_state.lifecycle,
        "post-crash lifecycle state must match pre-crash state"
    );
    check_assert_eq!(
        post_crash_run_state.is_terminal(),
        pre_crash_run_state.is_terminal(),
        "post-crash is_terminal must match pre-crash"
    );
    Ok(())
}

#[test]
fn replay_with_malformed_event_returns_replay_corruption() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(90);

    create_run_header(&journal, run)?;

    write_run_accepted(&journal, run)?;

    velvet_ballistics::lifecycle::cancel(run, &journal)?;

    journal.inject_raw_event(
        run,
        EventSeq::new(1),
        RecordKind::RunAccepted,
        &[0xDE, 0xAD, 0xBE, 0xEF],
    )?;

    let result = velvet_ballistics::lifecycle::replay(&journal);

    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::ReplayCorruption { .. })
        ),
        "replay with malformed event must return ReplayCorruption: {result:?}"
    );
    Ok(())
}

#[test]
fn replay_with_missing_event_returns_replay_corruption() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(91);

    create_run_header(&journal, run)?;

    journal.inject_seq_gap(run, EventSeq::new(0))?;

    let result = velvet_ballistics::lifecycle::replay(&journal);

    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::ReplayCorruption { .. })
        ),
        "replay with missing event must return ReplayCorruption: {result:?}"
    );
    Ok(())
}

#[test]
fn journal_lifecycle_rejects_an_intervening_cancellation() -> TestResult {
    use std::cell::Cell;
    use velvet_ballistics::lifecycle::JournalCommand;
    let (dir, journal) = temp_journal()?;
    let run = RunId::new(60);
    create_run_header(&journal, run)?;
    write_run_accepted(&journal, run)?;
    let started = JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(1),
        step: StepIdx::ZERO,
        attempt: 2,
    };
    journal.append_strict(&started)?;
    let mut expected = journal.events_for_run_full(run)?;
    let now = vb_core::UtcTimestamp::from_timestamp(100, 0).ok_or("clock")?;
    let cancelled = Cell::new(None);
    let result = JournalCommand::Cancel.apply_with_clock(run, &journal, || {
        if cancelled.get().is_none() {
            cancelled.set(Some(
                velvet_ballistics::lifecycle::cancel(run, &journal).is_ok(),
            ));
        }
        now
    });
    check_assert_eq!(cancelled.get(), Some(true));
    check_condition!(
        matches!(result, Err(vb_core::errors::CoreError::JournalWriteFailure {
        bead_id: Some(id), timestamp, ..
    }) if id == run && timestamp == now)
    );
    expected.push(JournalEvent::RunCancelled {
        run,
        seq: EventSeq::new(2),
        attempt: 2,
        reason: None,
    });
    drop(journal);
    let reopened = FjallJournal::open(dir.path(), None)?;
    check_assert_eq!(reopened.events_for_run_full(run)?, expected);
    Ok(())
}

#[test]
fn invalid_transition_error_includes_structured_diagnostics() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(70);

    let result = velvet_ballistics::lifecycle::cancel(run, &journal);
    let Err(vb_core::errors::CoreError::LifecycleInvalidTransition {
        code,
        context,
        timestamp: _,
        bead_id,
        command,
    }) = result
    else {
        return Err(format!(
            "expected LifecycleInvalidTransition with structured diagnostics: {result:?}"
        )
        .into());
    };
    check_condition!(code.code() != 0, "code must be non-zero");
    check_condition!(!context.is_empty(), "context must be non-empty");
    check_assert_eq!(bead_id, Some(run), "bead_id must match target");
    check_assert_eq!(command, Some("cancel"), "command must be Cancel");
    Ok(())
}

#[test]
fn duplicate_request_error_includes_structured_diagnostics() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(71);
    create_run_header(&journal, run)?;

    write_run_accepted(&journal, run)?;

    velvet_ballistics::lifecycle::cancel(run, &journal)?;

    let result = velvet_ballistics::lifecycle::cancel(run, &journal);
    let Err(vb_core::errors::CoreError::LifecycleDuplicateRequest {
        code,
        context,
        timestamp: _,
        bead_id,
        command,
    }) = result
    else {
        return Err(format!(
            "expected LifecycleDuplicateRequest with structured diagnostics: {result:?}"
        )
        .into());
    };
    check_condition!(code.code() != 0, "code must be non-zero");
    check_condition!(!context.is_empty(), "context must be non-empty");
    check_assert_eq!(bead_id, Some(run), "bead_id must match target");
    check_assert_eq!(command, Some("cancel"), "command must be Cancel");
    Ok(())
}

#[test]
fn stale_request_error_includes_structured_diagnostics() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(72);
    create_run_header(&journal, run)?;

    write_completed(&journal, run)?;

    let result = velvet_ballistics::lifecycle::cancel(run, &journal);
    let Err(vb_core::errors::CoreError::LifecycleStaleRequest {
        code,
        context,
        timestamp: _,
        bead_id,
        command,
    }) = result
    else {
        return Err(format!(
            "expected LifecycleStaleRequest with structured diagnostics: {result:?}"
        )
        .into());
    };
    check_condition!(code.code() != 0, "code must be non-zero");
    check_condition!(!context.is_empty(), "context must be non-empty");
    check_assert_eq!(bead_id, Some(run), "bead_id must match target");
    check_assert_eq!(command, Some("cancel"), "command must be Cancel");
    Ok(())
}
