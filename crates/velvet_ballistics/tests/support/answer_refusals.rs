use super::{TestResult, authority, temp_journal};
use vb_core::{RunId, StepIdx, UtcTimestamp, WorkflowDigest, errors::CoreError};
use vb_storage::{EventSeq, FjallJournal, JournalEvent as E, derive_lifecycle_state_from_events};
use velvet_ballistics::lifecycle::{AnswerValue, JournalCommand};

pub(super) fn replay(fixture: &str) -> TestResult {
    let mut cases = std::collections::BTreeSet::new();
    for line in fixture
        .lines()
        .filter(|line| line.starts_with("AnswerGuard\t"))
    {
        let mut fields = line.split('\t');
        let [
            Some("AnswerGuard"),
            Some(reason),
            Some(before),
            Some("Answer"),
            Some("Stale"),
            Some(after),
            None,
        ] = std::array::from_fn(|_| fields.next())
        else {
            return Err(format!("invalid answer guard {line}").into());
        };
        check_condition!(cases.insert(reason));
        refusal(reason, before, after)?;
    }
    check_assert_eq!(cases.len(), 8);
    Ok(())
}

fn refusal(reason: &str, before: &str, after: &str) -> TestResult {
    let (dir, journal) = temp_journal()?;
    let run = RunId::new(71);
    let mut artifact = authority::artifact()?;
    let mut events = authority::history(run, &artifact);
    let mut boundary_seq = authority::BOUNDARY;
    let step = StepIdx::new(1);
    let seq = EventSeq::new(3);
    match reason {
        "NotAsk" => events.push(E::WaitScheduledEvent {
            run,
            seq,
            step,
            attempt: 1,
        }),
        "Resolved" => events.push(E::AskAnsweredEvent {
            run,
            seq,
            step,
            attempt: 1,
        }),
        "StaleBoundary" => {
            events.push(E::AskAnsweredEvent {
                run,
                seq,
                step,
                attempt: 1,
            });
            events.push(E::AskScheduledEvent {
                run,
                seq: EventSeq::new(4),
                step,
                attempt: 1,
            });
        }
        "MissingAdmission" => {
            events.truncate(1);
            boundary_seq = EventSeq::new(1);
            events.push(E::AskScheduledEvent {
                run,
                seq: boundary_seq,
                step,
                attempt: 1,
            });
        }
        "ForeignWorkflow" => artifact.digest = WorkflowDigest::from_bytes([0x46; 32]),
        "InvalidArtifact" => artifact.ir.clear(),
        "InvalidStep" => {
            let Some(E::AskScheduledEvent { step, .. }) = events.last_mut() else {
                return Err("missing Ask".into());
            };
            *step = StepIdx::ZERO;
        }
        "InvalidHistory" => {
            events.push(E::RunFinished {
                run,
                seq,
                result: authority::ANSWER_SLOT,
                attempt: 1,
            });
            boundary_seq = EventSeq::new(4);
            events.push(E::AskScheduledEvent {
                run,
                seq: boundary_seq,
                step,
                attempt: 1,
            });
        }
        _ => return Err(format!("unknown answer guard {reason}").into()),
    }
    journal.append_strict_batch(&events)?;
    check_assert_eq!(
        format!("{:?}", derive_lifecycle_state_from_events(&events)),
        before
    );
    let command = JournalCommand::Answer {
        artifact: &artifact,
        boundary_seq,
        value: AnswerValue::Bool(true),
    };
    let now = UtcTimestamp::UNIX_EPOCH;
    let error = command.apply_with_clock(run, &journal, || now);
    check_condition!(
        matches!(&error, Err(CoreError::LifecycleStaleRequest { command: Some("answer"), context, bead_id: Some(id), timestamp, .. }) if context == reason && *id == run && *timestamp == now),
        "{reason}: {error:?}"
    );
    check_assert_eq!(journal.lifecycle_events(run)?, events);
    drop(journal);
    let reopened = FjallJournal::open(dir.path(), None)?;
    let rows = reopened.lifecycle_events(run)?;
    check_assert_eq!(rows, events);
    check_assert_eq!(
        format!("{:?}", derive_lifecycle_state_from_events(&rows)),
        after
    );
    Ok(())
}
