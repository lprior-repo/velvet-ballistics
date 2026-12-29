//! Real, artifact-bound repeat with two completed action tickets. Preserve
//! contiguous row numbers and valid keys in each negative history.
use super::*;
use JournalEvent as E;
use vb_storage::recovery::{load_run_plan, replay_events_for_plan};

const BODY: StepIdx = StepIdx::new(2);
const CONTROL: StepIdx = StepIdx::new(4);
const ACTION: ActionId = ActionId::new(0);

fn classify(event: &E) -> TestResult<Option<char>> {
    Ok(match event {
        E::StepStarted { step, .. } => {
            Some(char::from_digit(u32::from(step.get()), 10).ok_or("not a model step")?)
        }
        E::StepSucceeded { step, .. } if *step == CONTROL => Some('K'),
        E::ActionScheduledTicket { ticket, .. } if ticket.step == BODY => Some('S'),
        E::ActionCompletedEnvelope { ticket, .. } if ticket.step == BODY => Some('C'),
        E::RunFinished { .. } => Some('F'),
        _ => None,
    })
}

fn extra_call(history: &mut Vec<E>, run: RunId, template: &E) -> TestResult {
    let start = u64::try_from(history.len())?;
    history.push(E::StepStarted {
        run,
        seq: EventSeq::new(start),
        step: BODY,
        attempt: 1,
    });
    let mut schedule = template.clone();
    let E::ActionScheduledTicket { ticket, seq, .. } = &mut schedule else {
        return Err("not a schedule".into());
    };
    *seq = EventSeq::new(start.checked_add(1).ok_or("overflow")?);
    ticket.seq = SeqNo::new(ticket.seq.get().checked_add(1).ok_or("ticket overflow")?);
    ticket.idempotency_key = vb_core::action::compute_step_action_key(
        run,
        ticket.run_attempt,
        ticket.step,
        ticket.seq,
        ticket.action,
    );
    history.push(schedule);
    Ok(())
}

fn cuts(events: &[E], run: RunId) -> TestResult<Vec<Vec<E>>> {
    let mut cuts = Vec::new();
    let mut schedules = Vec::new();
    let mut completions = Vec::new();
    for (index, event) in events.iter().enumerate() {
        if classify(event)?.is_some() {
            cuts.push(events.get(..=index).ok_or("cut")?.to_vec());
        }
        match event {
            E::ActionScheduledTicket { .. } => schedules.push(event),
            E::ActionCompletedEnvelope { ticket, .. } => {
                let Some(E::ActionScheduledTicket {
                    ticket: scheduled, ..
                }) = schedules.last()
                else {
                    return Err("completion without schedule".into());
                };
                check_assert_eq!(ticket, scheduled);
                completions.push(index);
            }
            _ => (),
        }
    }
    let [first, second] = completions.as_slice() else {
        return Err("expected two completed calls".into());
    };
    let [_, template] = schedules.as_slice() else {
        return Err("expected two schedules".into());
    };
    for end in [*first, *second] {
        let mut no_edge = events.get(..=end).ok_or("completion")?.to_vec();
        extra_call(&mut no_edge, run, template)?;
        cuts.push(no_edge);
    }
    let check = events
        .iter()
        .position(|event| matches!(event,E::StepStarted{step,..} if *step==CONTROL))
        .ok_or("missing check start")?;
    let mut unfinished = events.get(..=check).ok_or("unfinished check")?.to_vec();
    extra_call(&mut unfinished, run, template)?;
    cuts.push(unfinished);
    let last = events
        .iter()
        .rposition(|event| matches!(event, E::StepSucceeded { step, .. } if *step == CONTROL))
        .ok_or("no final check")?;
    let mut exhausted = events.get(..=last).ok_or("final check")?.to_vec();
    extra_call(&mut exhausted, run, template)?;
    cuts.push(exhausted);
    let mut forged = events.get(..=*first).ok_or("first completion")?.to_vec();
    let mut success = events
        .iter()
        .find(|e| matches!(e,E::StepSucceeded{step,..} if *step==CONTROL))
        .ok_or("no repeat check")?
        .clone();
    if let E::StepSucceeded { seq, .. } = &mut success {
        *seq = EventSeq::new(u64::try_from(forged.len())?);
    }
    forged.push(success);
    extra_call(&mut forged, run, template)?;
    cuts.push(forged);
    Ok(cuts)
}

#[test]
fn repeat_action_replays_tlc_edges() -> TestResult {
    let (_dir, journal, run) = finished_repeat_action_run()?;
    let (plan, digests) = load_run_plan(&journal, run)?;
    let events = journal.events_for_run_full(run)?;
    let mut rows = Vec::new();
    for history in cuts(&events, run)? {
        let mut tracker = ActionReplayTracker::new();
        let mut path = String::new();
        for event in &history {
            if let Some(c) = classify(event)? {
                path.push(c);
            }
        }
        let verdict = match replay_events_for_plan(&history, &mut tracker, &plan, &digests) {
            Ok(actual) => {
                check_assert_eq!(actual, history);
                "accept"
            }
            Err(RecoveryError::NonIdempotentActionBlocked { action, step })
                if action == ACTION && step == BODY =>
            {
                "block"
            }
            other => return Err(format!("{path}: {other:?}").into()),
        };
        rows.push(format!(
            "{path}|{verdict}|{}",
            u8::from(tracker.has_completed(ACTION, BODY))
        ));
    }
    rows.sort();
    check_assert_eq!(
        rows.join("\n"),
        include_str!("../../../tests/fixtures/repeat_action_order.txt").trim_end()
    );
    Ok(())
}
