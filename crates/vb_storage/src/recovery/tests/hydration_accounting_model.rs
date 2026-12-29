//! Replay every prefix through both the event-only accounting pass and the
//! snapshot tail. Only the latter should publish the completed output.
use super::*;
use crate::recovery::hydrate::apply_replay_accounting;
use crate::test_assertions::TestResult;
use std::collections::BTreeSet;
use vb_core::RunFrame;

const ROWS: &str = include_str!("../../../tests/fixtures/hydration_accounting.txt");
const RUN: RunId = RunId::new(101);
const FIRST: StepIdx = StepIdx::ZERO;
const SECOND: StepIdx = StepIdx::new(1);
const OUTPUT: SlotIdx = SlotIdx::new(1);

fn event(op: &str, seq: u64) -> TestResult<JournalEvent> {
    let run = RUN;
    let seq = EventSeq::new(seq);
    let step = SECOND;
    let action = ActionId::new(2);
    let mut ticket = action_ticket(run, FIRST, ActionId::new(1));
    if op.starts_with("Wrong") {
        ticket.fencing_token = 1;
    }
    match op {
        "Ticket" | "WrongSchedule" => Ok(action_scheduled_ticket_event(
            run,
            seq,
            ticket,
            SlotIdx::ZERO,
            OUTPUT,
        )),
        "Other" => Ok(action_scheduled_ticket_event(
            run,
            seq,
            action_ticket(run, step, action),
            SlotIdx::ZERO,
            OUTPUT,
        )),
        "Complete" | "WrongComplete" => action_completed_envelope_event(
            run,
            seq,
            ticket,
            OUTPUT,
            SlotValue::I64(1234),
            Taint::Secret,
        ),
        "Legacy" => Ok(JournalEvent::ActionScheduled {
            run,
            seq,
            step,
            action,
            attempt: 1,
        }),
        "Done" => Ok(JournalEvent::ActionCompletedEvent {
            run,
            seq,
            step,
            action,
            attempt: 1,
        }),
        "Fail" => Ok(JournalEvent::ActionFailedEvent {
            run,
            seq,
            step,
            action,
            attempt: 1,
        }),
        _ => Err(format!("unknown accounting event {op}").into()),
    }
}

fn check_result(
    result: Result<u64, RecoveryError>,
    status: &str,
    count: u64,
    op: &str,
) -> TestResult {
    if status == "Ok" {
        check_condition!(result? == count);
        return Ok(());
    }
    let (expected_step, expected_detail) = match status {
        "Full" => (
            if op == "Ticket" { FIRST } else { SECOND },
            "parallel_in_flight overflow",
        ),
        "Empty" => (SECOND, "parallel_in_flight underflow"),
        "Divergent" => (FIRST, "divergent action schedule ticket"),
        "Missing" => (FIRST, "action completion envelope missing schedule ticket"),
        "Mismatch" => (
            FIRST,
            "action completion envelope does not match schedule ticket",
        ),
        _ => return Err(format!("unknown accounting verdict {status}").into()),
    };
    check_condition!(
        matches!(result, Err(RecoveryError::ReplayDivergence {step, ref detail})
        if step == expected_step && detail == expected_detail),
        "{op}: {result:?}, wanted {status}"
    );
    Ok(())
}

fn replay(row: &str) -> TestResult {
    let columns: Vec<_> = row.split('|').collect();
    let [limit, first, second, status, count, live, evidence] = columns.as_slice() else {
        return Err(format!("bad row {row}").into());
    };
    let limit: u16 = limit.parse()?;
    let count: u64 = count.parse()?;
    let live: u16 = live.parse()?;
    let mut events = vec![event(first, 1)?];
    let last = if *second == "-" {
        first
    } else {
        events.push(event(second, 2)?);
        second
    };
    let abi = [
        (ActionId::new(1), sample_digest(0xA1)),
        (ActionId::new(2), sample_digest(0xA1)),
    ];
    let mut tracker = ActionReplayTracker::new();
    for tail in [false, true] {
        let mut frame = RunFrame::new(RUN, FIRST, 2, 2)?;
        frame.set_max_parallel_in_flight(limit);
        frame.mark_running(FIRST)?;
        let result = if tail {
            apply_tail_events(&mut frame, &events, &mut tracker, &abi)
        } else {
            apply_replay_accounting(&mut frame, &events, RUN, &abi)
        };
        check_result(result, status, count, last)?;
        check_condition!(frame.parallel_in_flight() == live, "{row}, tail={tail}");
        check_condition!(frame.max_parallel_in_flight() == limit);
        if tail && *evidence == "Done" {
            check_condition!(frame.step_state(FIRST)? == StepState::Succeeded);
            check_condition!(*frame.read_slot(OUTPUT)? == SlotValue::I64(1234));
            check_condition!(frame.read_taint(OUTPUT)? == Taint::Secret);
        } else {
            check_condition!(frame.step_state(FIRST)? == StepState::Running);
            check_condition!(matches!(frame.read_slot(OUTPUT),
                Err(vb_core::CoreError::SlotUninitialized { slot }) if slot == OUTPUT));
        }
    }
    let ticket = action_ticket(RUN, FIRST, ActionId::new(1));
    let legacy = ActionId::new(2);
    check_condition!(tracker.has_completed(legacy, SECOND) == (*last == "Done" && *status == "Ok"));
    check_condition!(tracker.has_failed(legacy, SECOND) == (*last == "Fail" && *status == "Ok"));
    check_condition!(tracker.has_completed(ticket.action, FIRST) == (*evidence == "Done"));
    if *evidence == "None" {
        check_condition!(tracker.scheduled_slots(ticket.action, FIRST).is_none());
    } else {
        tracker.require_scheduled_ticket(ticket, OUTPUT, sample_digest(0xA1))?;
    }
    check_condition!(
        tracker.scheduled_slots(ActionId::new(2), SECOND).is_some()
            == (*last == "Other" && *status == "Ok")
    );
    Ok(())
}

#[test]
fn hydration_accounting_model_replays_tlc_seeds() -> TestResult {
    let mut seen = BTreeSet::new();
    for row in ROWS.lines() {
        check_condition!(seen.insert(row.split('|').take(3).collect::<Vec<_>>()));
        replay(row).map_err(|error| format!("{row}: {error}"))?;
    }
    check_condition!(
        seen.len() == 37,
        "missing accounting prefixes: {}",
        seen.len()
    );
    Ok(())
}
