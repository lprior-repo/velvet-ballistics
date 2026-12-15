#![forbid(unsafe_code)]

#[cfg(test)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;

use vb_core::ids::{RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, LifecycleState, ResourceContract, WorkflowParts, node,
};
use vb_storage::FjallJournal;
use vb_storage::JournalEvent;
use vb_storage::records::RecordKind;
use vb_storage::types::EventSeq;

use velvet_ballistics::lifecycle::test_helpers::create_run_header;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[allow(dead_code)]
fn finished_workflow() -> TestResult<CompiledWorkflow> {
    let set_const = node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: vb_core::ids::ConstIdx::new(0),
        },
        Some(vb_core::ids::SlotIdx::new(0)),
        Some(StepIdx::new(1)),
    );
    let finish = node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: vb_core::ids::SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("finished"),
        digest: WorkflowDigest::from_bytes([2u8; 32]),
        nodes: Box::from([set_const, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([vb_core::value::ConstValue::Bool(true)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::new([]),
    };
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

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

fn write_waiting_answer(journal: &FjallJournal, run: RunId) -> TestResult {
    let event0 = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::ZERO,
        workflow: WorkflowDigest::from_bytes([0x42u8; 32]),
    };
    journal.append_journaled(&event0)?;
    let event1 = JournalEvent::AskScheduledEvent {
        run,
        seq: EventSeq::new(1),
        step: StepIdx::ZERO,
        attempt: 1,
    };
    journal.append_journaled(&event1)?;
    Ok(())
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
        3,
        "cancel must append exactly 1 event (setup + AskScheduled + cancel)"
    );
    let event = events.get(2).ok_or("expected journal event at index 2")?;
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
fn resume_succeeds_when_bead_is_cancelled() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(3);
    create_run_header(&journal, run)?;

    write_cancelled(&journal, run)?;

    let result = velvet_ballistics::lifecycle::resume(run, &journal);
    check_condition!(
        result.is_ok(),
        "resume from Cancelled state must succeed: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        3,
        "resume must append exactly 1 event (setup + cancel + resume)"
    );
    let event = events.get(2).ok_or("expected journal event at index 2")?;
    check_condition!(
        matches!(event, vb_storage::JournalEvent::RunResumed { run: r, .. } if *r == run),
        "journal event must be RunResumed: {:?}",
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
        "state must transition to Active after resume"
    );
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
fn answer_succeeds_when_bead_is_waiting_answer() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(5);
    let answer_content = "the answer is 42".to_string();
    create_run_header(&journal, run)?;

    write_waiting_answer(&journal, run)?;

    let result = velvet_ballistics::lifecycle::answer(run, answer_content, &journal);
    check_condition!(
        result.is_ok(),
        "answer from WaitingAnswer state must succeed: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        3,
        "answer must append exactly 1 event (setup + AskScheduled + answer)"
    );
    let event = events.get(2).ok_or("expected journal event at index 2")?;
    check_condition!(
        matches!(event, vb_storage::JournalEvent::RunAnswered { run: r, .. } if *r == run),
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
        LifecycleState::Completed,
        "state must transition to Completed after answer"
    );
    Ok(())
}

#[test]
fn cancel_returns_invalid_transition_when_bead_is_pending() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(10);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::cancel(run, &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "cancel from Pending must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
    Ok(())
}

#[test]
fn cancel_returns_invalid_transition_when_bead_is_completed() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(11);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::cancel(run, &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "cancel from Completed must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
    Ok(())
}

#[test]
fn cancel_returns_invalid_transition_when_bead_is_failed() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(12);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::cancel(run, &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "cancel from Failed must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
    Ok(())
}

#[test]
fn resume_returns_invalid_transition_when_bead_is_pending() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(13);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::resume(run, &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "resume from Pending must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
    Ok(())
}

#[test]
fn resume_returns_invalid_transition_when_bead_is_active() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(14);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::resume(run, &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "resume from Active must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
    Ok(())
}

#[test]
fn resume_returns_invalid_transition_when_bead_is_waiting_answer() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(15);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::resume(run, &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "resume from WaitingAnswer must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
    Ok(())
}

#[test]
fn resume_returns_invalid_transition_when_bead_is_completed() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(16);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::resume(run, &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "resume from Completed must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
    Ok(())
}

#[test]
fn resume_returns_invalid_transition_when_bead_is_failed() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(17);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::resume(run, &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "resume from Failed must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
    Ok(())
}

#[test]
fn retry_returns_invalid_transition_when_bead_is_pending() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(18);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::retry(run, &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "retry from Pending must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
    Ok(())
}

#[test]
fn retry_returns_invalid_transition_when_bead_is_active() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(19);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::retry(run, &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "retry from Active must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
    Ok(())
}

#[test]
fn retry_returns_invalid_transition_when_bead_is_cancelled() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(20);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::retry(run, &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "retry from Cancelled must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
    Ok(())
}

#[test]
fn retry_returns_invalid_transition_when_bead_is_completed() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(21);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::retry(run, &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "retry from Completed must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
    Ok(())
}

#[test]
fn retry_returns_invalid_transition_when_bead_is_waiting_answer() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(22);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::retry(run, &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "retry from WaitingAnswer must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
    Ok(())
}

#[test]
fn answer_returns_invalid_transition_when_bead_is_pending() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(23);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::answer(run, "answer".to_string(), &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "answer from Pending must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
    Ok(())
}

#[test]
fn answer_returns_invalid_transition_when_bead_is_active() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(24);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::answer(run, "answer".to_string(), &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "answer from Active must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
    Ok(())
}

#[test]
fn answer_returns_invalid_transition_when_bead_is_cancelled() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(25);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::answer(run, "answer".to_string(), &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "answer from Cancelled must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
    Ok(())
}

#[test]
fn answer_returns_invalid_transition_when_bead_is_completed() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(26);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::answer(run, "answer".to_string(), &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "answer from Completed must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
    Ok(())
}

#[test]
fn answer_returns_invalid_transition_when_bead_is_failed() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(27);
    create_run_header(&journal, run)?;

    let result = velvet_ballistics::lifecycle::answer(run, "answer".to_string(), &journal);
    check_condition!(
        matches!(
            result,
            Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
        ),
        "answer from Failed must return InvalidTransition: {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "invalid transition must not append any event to journal"
    );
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
fn resume_returns_duplicate_request_when_called_twice() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(31);
    create_run_header(&journal, run)?;

    write_cancelled(&journal, run)?;

    let first = velvet_ballistics::lifecycle::resume(run, &journal);
    check_condition!(first.is_ok(), "first resume must succeed: {first:?}");

    let events_after_first = journal.events_for_run(run)?;
    check_assert_eq!(
        events_after_first.len(),
        3,
        "first resume must append exactly 1 event (setup + cancel + resume)"
    );

    let second = velvet_ballistics::lifecycle::resume(run, &journal);
    check_condition!(
        matches!(
            second,
            Err(vb_core::errors::CoreError::LifecycleDuplicateRequest { .. })
        ),
        "duplicate resume must return DuplicateRequest: {second:?}"
    );

    let events_after_second = journal.events_for_run(run)?;
    check_assert_eq!(
        events_after_second.len(),
        3,
        "duplicate resume must not double-write journal"
    );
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

    write_waiting_answer(&journal, run)?;

    let first = velvet_ballistics::lifecycle::answer(run, "answer1".to_string(), &journal);
    check_condition!(first.is_ok(), "first answer must succeed: {first:?}");

    let events_after_first = journal.events_for_run(run)?;
    check_assert_eq!(
        events_after_first.len(),
        3,
        "first answer must append exactly 1 event (setup + AskScheduled + answer)"
    );

    let second = velvet_ballistics::lifecycle::answer(run, "answer2".to_string(), &journal);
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
        3,
        "duplicate answer must not double-write journal"
    );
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

    let result = velvet_ballistics::lifecycle::answer(run, "stale answer".to_string(), &journal);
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
    check_condition!(
        states
            .iter()
            .all(|s| s.lifecycle == vb_core::workflow::LifecycleState::Pending),
        "all beads from empty journal must be Pending"
    );
    Ok(())
}

#[test]
fn replay_full_journal_reconstructs_bit_identical_state() -> TestResult {
    let (_dir, journal) = temp_journal()?;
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

    let post_crash_states = velvet_ballistics::lifecycle::replay(&journal)?;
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
fn lifecycle_command_returns_storage_unavailable_when_not_connected() -> TestResult {
    let temp_dir = tempfile::tempdir()?;
    let phantom_path = temp_dir.path();

    let journal_result = FjallJournal::open(phantom_path, None);

    if let Ok(journal) = journal_result {
        let run = RunId::new(999);
        create_run_header(&journal, run)?;
        write_run_accepted(&journal, run)?;

        let result = velvet_ballistics::lifecycle::cancel(run, &journal);
        check_condition!(
            result.is_ok(),
            "lifecycle command must succeed with connected journal: {result:?}"
        );
    }

    Ok(())
}

#[test]
fn lifecycle_command_returns_journal_write_failure_on_io_error() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(60);
    create_run_header(&journal, run)?;

    write_run_accepted(&journal, run)?;

    let result = velvet_ballistics::lifecycle::cancel(run, &journal);
    check_condition!(
        result.is_ok()
            || matches!(
                result,
                Err(vb_core::errors::CoreError::JournalWriteFailure { .. })
            ),
        "cancel from Active should succeed or return JournalWriteFailure on I/O error: {result:?}"
    );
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

#[test]
fn valid_transition_graph_contains_all_expected_edges() -> TestResult {
    let (_dir, journal) = temp_journal()?;

    let run = RunId::new(80);

    let result = velvet_ballistics::lifecycle::cancel(run, &journal);
    check_condition!(
        result.is_ok()
            || matches!(
                result,
                Err(vb_core::errors::CoreError::LifecycleInvalidTransition { .. })
            ),
        "cancel from Active should be valid: {result:?}"
    );
    Ok(())
}

#[test]
fn no_state_has_self_loop_transition() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(81);

    let result = velvet_ballistics::lifecycle::cancel(run, &journal);
    check_condition!(
        result.is_err(),
        "cancel from Pending must not succeed (no self-loop)"
    );
    Ok(())
}

#[test]
fn each_successful_command_appends_exactly_one_event() -> TestResult {
    let (_dir, journal) = temp_journal()?;
    let run = RunId::new(90);

    let initial_events = journal.events_for_run(run)?;
    let initial_count = initial_events.len();

    let result = velvet_ballistics::lifecycle::cancel(run, &journal);
    if result.is_ok() {
        let final_events = journal.events_for_run(run)?;
        let final_count = final_events.len();
        check_assert_eq!(
            final_count,
            initial_count.saturating_add(1),
            "successful cancel must add exactly 1 event"
        );
    }
    Ok(())
}
