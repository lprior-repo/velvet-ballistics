//! Every reachable single-step edge is replayed from its source state. An
//! invalid target is just past the frame and must leave the live step alone.
use super::{ApplyOutcome, apply_signal_event, apply_tail_events};
use crate::recovery::{ActionReplayTracker, RecoveryError};
use crate::test_assertions::TestResult;
use crate::{EventSeq, JournalEvent};
use std::collections::BTreeSet;
use vb_core::{RunFrame, RunId, StepIdx};

const ROWS: &str = include_str!("../../../tests/fixtures/hydration_signals.txt");
const STATES: [&str; 8] = [
    "Pending",
    "Running",
    "Waiting",
    "Asking",
    "Succeeded",
    "Failed",
    "Skipped",
    "Cancelled",
];
const OPS: [&str; 7] = [
    "Wait",
    "Ask",
    "Timeout",
    "BadWait",
    "BadAsk",
    "BadTimeout",
    "Other",
];

fn seeded(run: RunId, state: &str) -> TestResult<RunFrame> {
    let step = StepIdx::ZERO;
    let mut frame = RunFrame::new(run, step, 1, 0)?;
    match state {
        "Pending" => (),
        "Running" => frame.mark_running(step)?,
        "Waiting" => {
            frame.mark_running(step)?;
            frame.mark_waiting(step)?;
        }
        "Asking" => {
            frame.mark_running(step)?;
            frame.mark_asking(step)?;
        }
        "Succeeded" => frame.mark_succeeded(step)?,
        "Failed" => frame.mark_failed(step)?,
        "Skipped" => frame.mark_skipped(step)?,
        "Cancelled" => frame.mark_cancelled(step)?,
        _ => return Err(format!("unknown state {state}").into()),
    }
    check_assert_eq!(format!("{:?}", frame.step_state(step)?), state);
    Ok(frame)
}

fn signal(run: RunId, step: StepIdx, op: &str) -> TestResult<JournalEvent> {
    let seq = EventSeq::new(1);
    Ok(match op {
        "Wait" | "BadWait" => JournalEvent::WaitScheduledEvent {
            run,
            seq,
            step,
            attempt: 1,
        },
        "Ask" | "BadAsk" => JournalEvent::AskScheduledEvent {
            run,
            seq,
            step,
            attempt: 1,
        },
        "Timeout" | "BadTimeout" => JournalEvent::AskTimedOutEvent {
            run,
            seq,
            step,
            attempt: 1,
        },
        "Other" => JournalEvent::RunAccepted {
            run,
            seq,
            workflow: vb_core::WorkflowDigest::from_bytes([1; 32]),
        },
        _ => return Err(format!("unknown operation {op}").into()),
    })
}

fn replay(before: &str, op: &str, after: &str, outcome: &str) -> TestResult {
    let run = RunId::new(42);
    let step = StepIdx::new(u16::from(op.starts_with("Bad")));
    let event = signal(run, step, op)?;
    let mut frame = seeded(run, before)?;
    let mut direct = seeded(run, before)?;
    let result = apply_signal_event(&mut direct, &event);
    let mut tracker = ActionReplayTracker::new();
    let tail = apply_tail_events(&mut frame, &[event], &mut tracker, &[]);
    match outcome {
        "Executed" => {
            check_assert_eq!(result?, ApplyOutcome::Executed);
            check_assert_eq!(tail?, 1);
        }
        "NotApplicable" => {
            check_assert_eq!(result?, ApplyOutcome::NotApplicable);
            check_assert_eq!(tail?, 0);
        }
        detail => {
            for error in [result.err(), tail.err()] {
                check_condition!(
                    matches!(error, Some(RecoveryError::ReplayDivergence { step: at, detail: ref why }) if at == step && why == detail),
                    "{before}/{op}: {error:?}"
                );
            }
        }
    }
    for observed in [direct, frame] {
        check_assert_eq!(
            format!("{:?}", observed.step_state(StepIdx::ZERO)?),
            after,
            "{before}/{op}"
        );
    }
    Ok(())
}

#[test]
fn hydration_signals_model_replays_tlc_seeds() -> TestResult {
    let mut seen = BTreeSet::new();
    for row in ROWS.lines() {
        let columns: Vec<_> = row.split('|').collect();
        let [before, op, after, outcome] = columns.as_slice() else {
            return Err(format!("malformed row {row}").into());
        };
        check_condition!(seen.insert((*before, *op)), "duplicate edge: {row}");
        replay(before, op, after, outcome)?;
    }
    for state in STATES {
        for op in OPS {
            check_condition!(seen.contains(&(state, op)), "missing {state}/{op}");
        }
    }
    check_assert_eq!(seen.len(), STATES.len() * OPS.len());
    Ok(())
}
