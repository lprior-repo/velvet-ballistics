//! Replay the tail directly. This tests the transitions, not whether a server
//! would admit a snapshot or allow a pending action to resume.
use super::*;
use crate::test_assertions::TestResult;
use vb_core::RunFrame;

#[test]
fn tail_replay_signal_timeout_only_fails_the_asking_step() -> TestResult {
    let run = RunId::new(91);
    let wait = StepIdx::ZERO;
    let ask = StepIdx::new(1);
    let mut frame = RunFrame::new(run, wait, 2, 0)?;
    let mut tracker = ActionReplayTracker::new();
    let events = [
        JournalEvent::WaitScheduledEvent {
            run,
            seq: EventSeq::new(1),
            step: wait,
            attempt: 1,
        },
        JournalEvent::AskScheduledEvent {
            run,
            seq: EventSeq::new(2),
            step: ask,
            attempt: 1,
        },
        JournalEvent::AskTimedOutEvent {
            run,
            seq: EventSeq::new(3),
            step: ask,
            attempt: 1,
        },
    ];
    check_condition!(apply_tail_events(&mut frame, &events[..2], &mut tracker, &[])? == 2);
    check_condition!(frame.step_state(wait)? == StepState::Waiting);
    check_condition!(frame.step_state(ask)? == StepState::Asking);
    check_condition!(apply_tail_events(&mut frame, &events[2..], &mut tracker, &[])? == 1);
    check_condition!(frame.step_state(wait)? == StepState::Waiting);
    check_condition!(frame.step_state(ask)? == StepState::Failed);
    Ok(())
}

#[test]
fn tail_replay_resolutions_release_each_action_once() -> TestResult {
    let run = RunId::new(92);
    let (a, b) = (ActionId::new(1), ActionId::new(2));
    let (first, second) = (StepIdx::ZERO, StepIdx::new(1));
    let mut frame = RunFrame::new(run, first, 2, 0)?;
    frame.set_max_parallel_in_flight(2);
    let mut tracker = ActionReplayTracker::new();
    let events = [
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(1),
            step: first,
            action: a,
            attempt: 1,
        },
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(2),
            step: second,
            action: b,
            attempt: 1,
        },
        JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(3),
            step: first,
            action: a,
            attempt: 1,
        },
        JournalEvent::ActionFailedEvent {
            run,
            seq: EventSeq::new(4),
            step: second,
            action: b,
            attempt: 1,
        },
    ];
    for (event, expected) in events.iter().zip([1, 2, 1, 0]) {
        let one = std::slice::from_ref(event);
        check_condition!(apply_tail_events(&mut frame, one, &mut tracker, &[])? == 1);
        check_condition!(frame.parallel_in_flight() == expected);
        check_condition!(frame.max_parallel_in_flight() == 2);
    }
    for (event, id, at) in [(&events[2], a, first), (&events[3], b, second)] {
        let one = std::slice::from_ref(event);
        check_condition!(
            matches!(apply_tail_events(&mut frame, one, &mut tracker, &[]),
            Err(RecoveryError::NonIdempotentActionBlocked { action, step }) if action == id && step == at)
        );
        check_condition!(frame.parallel_in_flight() == 0);
    }
    Ok(())
}

#[test]
fn tail_replay_duplicate_envelopes_preserve_secret_output_and_count_once() -> TestResult {
    let run = RunId::new(93);
    let step = StepIdx::ZERO;
    let mut frame = RunFrame::new(run, step, 1, 2)?;
    frame.set_max_parallel_in_flight(1);
    frame.mark_running(step)?;
    let mut tracker = ActionReplayTracker::new();
    let ticket = action_ticket(run, step, ActionId::new(1));
    let abi = [(ticket.action, sample_digest(0xA1))];
    let output = SlotIdx::new(1);
    let value = SlotValue::I64(-65);
    for (seq, expected) in [(1, 1), (2, 0)] {
        let event =
            action_scheduled_ticket_event(run, EventSeq::new(seq), ticket, SlotIdx::ZERO, output);
        check_condition!(apply_tail_events(&mut frame, &[event], &mut tracker, &abi)? == expected);
        check_condition!(frame.parallel_in_flight() == 1);
    }
    for (seq, expected) in [(3, 1), (4, 0)] {
        let event = action_completed_envelope_event(
            run,
            EventSeq::new(seq),
            ticket,
            output,
            value,
            Taint::Secret,
        )?;
        check_condition!(apply_tail_events(&mut frame, &[event], &mut tracker, &abi)? == expected);
        check_condition!(frame.parallel_in_flight() == 0);
        check_condition!(frame.step_state(step)? == StepState::Succeeded);
        check_condition!(*frame.read_slot(output)? == value);
        check_condition!(frame.read_taint(output)? == Taint::Secret);
        check_condition!(frame.max_parallel_in_flight() == 1);
    }
    Ok(())
}

#[test]
fn tail_replay_over_cap_never_grants_an_extra_lane() -> TestResult {
    let run = RunId::new(94);
    let mut frame = RunFrame::new(run, StepIdx::ZERO, 2, 0)?;
    frame.set_max_parallel_in_flight(1);
    frame.add_parallel_in_flight(1)?;
    let mut tracker = ActionReplayTracker::new();
    let event = JournalEvent::ActionScheduled {
        run,
        seq: EventSeq::new(2),
        step: StepIdx::new(1),
        action: ActionId::new(2),
        attempt: 1,
    };
    check_condition!(
        matches!(apply_tail_events(&mut frame, &[event], &mut tracker, &[]),
        Err(RecoveryError::ReplayDivergence { step, detail })
        if step == StepIdx::new(1) && detail == "parallel_in_flight overflow")
    );
    check_condition!(frame.parallel_in_flight() == 1);
    check_condition!(frame.max_parallel_in_flight() == 1);
    Ok(())
}

#[test]
fn tail_replay_completion_needs_a_matching_schedule() -> TestResult {
    let run = RunId::new(95);
    let step = StepIdx::ZERO;
    let mut frame = RunFrame::new(run, step, 1, 2)?;
    frame.set_max_parallel_in_flight(1);
    frame.mark_running(step)?;
    let mut tracker = ActionReplayTracker::new();
    let ticket = action_ticket(run, step, ActionId::new(1));
    let abi = [(ticket.action, sample_digest(0xA1))];
    let event = action_completed_envelope_event(
        run,
        EventSeq::new(1),
        ticket,
        SlotIdx::new(1),
        SlotValue::Null,
        Taint::Clean,
    )?;
    check_condition!(
        matches!(apply_tail_events(&mut frame, &[event], &mut tracker, &abi),
        Err(RecoveryError::ReplayDivergence { step: at, detail })
        if at == step && detail == "action completion envelope missing schedule ticket")
    );
    check_condition!(frame.step_state(step)? == StepState::Running);
    check_condition!(frame.parallel_in_flight() == 0);
    Ok(())
}

#[test]
fn tail_replay_legacy_completion_cannot_release_an_empty_frame() -> TestResult {
    let run = RunId::new(96);
    let step = StepIdx::ZERO;
    let mut frame = RunFrame::new(run, step, 1, 0)?;
    frame.set_max_parallel_in_flight(1);
    let mut tracker = ActionReplayTracker::new();
    let action = ActionId::new(1);
    let event = JournalEvent::ActionCompletedEvent {
        run,
        seq: EventSeq::new(1),
        step,
        action,
        attempt: 1,
    };
    check_condition!(
        matches!(apply_tail_events(&mut frame, &[event], &mut tracker, &[]),
        Err(RecoveryError::ReplayDivergence { step: at, .. }) if at == step)
    );
    check_condition!(!tracker.is_resolved(action, step));
    check_condition!(frame.parallel_in_flight() == 0);
    Ok(())
}

#[test]
fn tail_replay_over_cap_ticket_never_becomes_schedule_evidence() -> TestResult {
    let run = RunId::new(97);
    let step = StepIdx::ZERO;
    let mut frame = RunFrame::new(run, step, 1, 2)?;
    frame.set_max_parallel_in_flight(0);
    let mut tracker = ActionReplayTracker::new();
    let ticket = action_ticket(run, step, ActionId::new(1));
    let abi = [(ticket.action, sample_digest(0xA1))];
    let output = SlotIdx::new(1);
    for seq in [1, 2] {
        let event =
            action_scheduled_ticket_event(run, EventSeq::new(seq), ticket, SlotIdx::ZERO, output);
        check_condition!(
            matches!(apply_tail_events(&mut frame, &[event], &mut tracker, &abi),
            Err(RecoveryError::ReplayDivergence { step: at, detail })
            if at == step && detail == "parallel_in_flight overflow")
        );
        check_condition!(tracker.scheduled_slots(ticket.action, step).is_none());
        check_condition!(frame.parallel_in_flight() == 0);
    }
    Ok(())
}

#[test]
fn replay_accounting_counts_effects_without_turning_peak_into_authority() -> TestResult {
    use crate::recovery::hydrate::apply_replay_accounting;
    let run = RunId::new(98);
    let step = StepIdx::ZERO;
    let mut frame = RunFrame::new(run, step, 2, 2)?;
    frame.set_max_parallel_in_flight(3);
    let ticket = action_ticket(run, step, ActionId::new(1));
    let abi = [(ticket.action, sample_digest(0xA1))];
    let output = SlotIdx::new(1);
    let schedule =
        |seq| action_scheduled_ticket_event(run, EventSeq::new(seq), ticket, SlotIdx::ZERO, output);
    let complete = |seq| {
        action_completed_envelope_event(
            run,
            EventSeq::new(seq),
            ticket,
            output,
            SlotValue::I64(64),
            Taint::Secret,
        )
    };
    let events = [
        schedule(1),
        schedule(2),
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::new(1),
            action: ActionId::new(2),
            attempt: 1,
        },
        complete(4)?,
        complete(5)?,
        JournalEvent::ActionFailedEvent {
            run,
            seq: EventSeq::new(6),
            step: StepIdx::new(1),
            action: ActionId::new(2),
            attempt: 1,
        },
    ];
    check_condition!(apply_replay_accounting(&mut frame, &events, run, &abi)? == 4);
    check_condition!(frame.parallel_in_flight() == 0);
    check_condition!(frame.max_parallel_in_flight() == 3);
    Ok(())
}
