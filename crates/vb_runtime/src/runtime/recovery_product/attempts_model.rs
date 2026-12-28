use super::RunAttemptRows;
use crate::recovery::readers::read;
use vb_core::{ActionId, RunId, StepIdx};
use vb_storage::{EventSeq, JournalEvent};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn row(kind: u8, attempt: u16, seq: EventSeq) -> Check<JournalEvent> {
    let (run, step) = (RunId::new(1), StepIdx::ZERO);
    Ok(match kind {
        b'S' => JournalEvent::StepStarted {
            run,
            seq,
            step,
            attempt,
        },
        b'F' => JournalEvent::RunFailedEvent { run, seq, attempt },
        b'W' => JournalEvent::WaitResolvedEvent {
            run,
            seq,
            step,
            attempt,
        },
        b'A' => JournalEvent::ActionFailedEvent {
            run,
            seq,
            step,
            action: ActionId::new(0),
            attempt,
        },
        b'K' => JournalEvent::RetryCheckpoint {
            run,
            seq,
            attempt,
            step,
            payload_digest: [0; 32],
            payload: Vec::new(),
        },
        b'R' => JournalEvent::RunResumed {
            run,
            seq,
            timestamp: vb_core::UtcTimestamp::UNIX_EPOCH,
        },
        _ => return Err("unknown row".into()),
    })
}

/// Every history of `specs/tla/RunEpoch.tla`, read by the production authority.
#[test]
fn run_epoch_histories_are_judged_as_tlc_says() -> Check {
    let rows = include_str!("../../../tests/fixtures/run_epoch.txt");
    for line in rows.lines() {
        let (history, expected) = line.split_once('|').ok_or("row without verdict")?;
        let mut events = Vec::new();
        for (pair, seq) in history.as_bytes().chunks_exact(2).zip(0..) {
            let attempt = u16::from(pair[1] - b'0');
            events.push(row(pair[0], attempt, EventSeq::new(seq))?);
        }
        let accepted = read(RunAttemptRows::default(), &events)
            .validate()
            .is_ok();
        assert_eq!(if accepted { "1" } else { "0" }, expected, "{history}");
    }
    assert_eq!(rows.lines().count(), 1088);
    Ok(())
}
