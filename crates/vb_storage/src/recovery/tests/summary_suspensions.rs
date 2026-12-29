use super::*;
use crate::recovery::{RecoveredSlotEntry, RecoveryFrameSeed, RecoveryFrameSeedBuilder};
use crate::test_assertions::TestResult;

// The resumed ask copies its answer before a later step writes to that same
// input slot. The copy has no capture row: it must come from the original
// answer, not from the final contents of the slot or the action output.
fn plan() -> Result<CompiledWorkflow, vb_core::WorkflowError> {
    let step = StepIdx::new;
    let slot = SlotIdx::new;
    let nodes = vec![
        set_const_zero(),
        vb_core::workflow::node_with_handler(
            step(1),
            CompiledNodeKind::Do {
                action: ActionId::new(0),
                input: slot(0),
            },
            Some(slot(1)),
            Some(WAIT),
            HANDLER,
            Some(slot(1)),
        ),
        node(
            HANDLER,
            CompiledNodeKind::Copy { source: slot(1) },
            Some(slot(4)),
            Some(WAIT),
        ),
        node(
            WAIT,
            CompiledNodeKind::WaitUntil {
                deadline_slot: slot(1),
            },
            None,
            Some(ASK),
        ),
        node(
            ASK,
            CompiledNodeKind::Ask {
                prompt: slot(0),
                timeout_slot: None.into(),
            },
            Some(slot(2)),
            Some(RESUME),
        ),
        node(
            RESUME,
            CompiledNodeKind::AskResume { answer: slot(2) },
            Some(slot(3)),
            Some(OVERWRITE),
        ),
        node(
            OVERWRITE,
            CompiledNodeKind::SetConst {
                value: vb_core::ConstIdx::new(0),
            },
            Some(slot(2)),
            Some(step(7)),
        ),
        node(
            step(7),
            CompiledNodeKind::Finish { result: slot(3) },
            None,
            None,
        ),
    ];
    CompiledWorkflow::try_from_parts(WorkflowParts {
        nodes: nodes.into(),
        slot_count: 5,
        ..deterministic_parts()
    })
}

const RUN: RunId = RunId::new(945);
const ANSWER: SlotIdx = SlotIdx::new(2);
const ACTION: StepIdx = StepIdx::new(1);
const HANDLER: StepIdx = StepIdx::new(2);
const WAIT: StepIdx = StepIdx::new(3);
const ASK: StepIdx = StepIdx::new(4);
const RESUME: StepIdx = StepIdx::new(5);
const OVERWRITE: StepIdx = StepIdx::new(6);

fn prefix() -> (Vec<JournalEvent>, ActionTicket) {
    let ticket = recovery_action_ticket(RUN, ACTION, ActionId::new(0));
    let seq = EventSeq::new;
    (
        vec![
            accepted_event(RUN, seq(0), sample_digest(44)),
            started_event(RUN, seq(1), StepIdx::ZERO),
            succeeded_event(RUN, seq(2), StepIdx::ZERO, SlotIdx::ZERO),
            started_event(RUN, seq(3), ACTION),
            recovery_action_scheduled_ticket_event(
                RUN,
                seq(4),
                ticket,
                SlotIdx::ZERO,
                SlotIdx::new(1),
            ),
        ],
        ticket,
    )
}

fn captured(seq: u64, slot: SlotIdx, value: i64, taint: Taint) -> TestResult<JournalEvent> {
    Ok(JournalEvent::SlotWrittenEvent {
        run: RUN,
        seq: EventSeq::new(seq),
        slot,
        value: Some(postcard::to_allocvec(&SlotValue::I64(value))?),
        extra: Some(
            crate::slot_extra::encode_slot_written_extra(taint, None)
                .map_err(|error| format!("capture taint: {error:?}"))?,
        ),
        attempt: 1,
    })
}

fn after_wait_and_ask(first: u64) -> TestResult<[JournalEvent; 13]> {
    let number = |offset| {
        first
            .checked_add(offset)
            .ok_or("suspension sequence overflow")
    };
    let seq = |offset| number(offset).map(EventSeq::new);
    Ok([
        started_event(RUN, seq(0)?, WAIT),
        JournalEvent::WaitScheduledEvent {
            run: RUN,
            seq: seq(1)?,
            step: WAIT,
            attempt: 1,
        },
        JournalEvent::WaitResolvedEvent {
            run: RUN,
            seq: seq(2)?,
            step: WAIT,
            attempt: 1,
        },
        started_event(RUN, seq(3)?, ASK),
        JournalEvent::AskScheduledEvent {
            run: RUN,
            seq: seq(4)?,
            step: ASK,
            attempt: 1,
        },
        captured(number(5)?, ANSWER, 97, Taint::Secret)?,
        JournalEvent::AskAnsweredEvent {
            run: RUN,
            seq: seq(6)?,
            step: ASK,
            attempt: 1,
        },
        succeeded_event(RUN, seq(7)?, ASK, ANSWER),
        started_event(RUN, seq(8)?, RESUME),
        succeeded_event(RUN, seq(9)?, RESUME, SlotIdx::new(3)),
        started_event(RUN, seq(10)?, OVERWRITE),
        captured(number(11)?, ANSWER, 42, Taint::Clean)?,
        succeeded_event(RUN, seq(12)?, OVERWRITE, ANSWER),
    ])
}

fn success_events() -> TestResult<Vec<JournalEvent>> {
    let (mut events, ticket) = prefix();
    events.push(recovery_action_completed_envelope_event(
        RUN,
        EventSeq::new(5),
        ticket,
        SlotIdx::new(1),
        SlotValue::I64(42),
        Taint::Clean,
    )?);
    events.extend(after_wait_and_ask(6)?);
    Ok(events)
}

fn assert_slot(seed: &RecoveryFrameSeed, slot: u16, value: i64, taint: Taint) -> TestResult {
    check_condition!(seed.slots.contains(&RecoveredSlotEntry {
        slot: SlotIdx::new(slot),
        value: SlotValue::I64(value),
        taint,
    }));
    Ok(())
}

fn assert_state(seed: &RecoveryFrameSeed, step: StepIdx, state: RecoveredStepState) -> TestResult {
    check_condition!(
        seed.steps
            .iter()
            .any(|entry| entry.step == step && entry.state == state)
    );
    Ok(())
}

#[test]
fn frame_seed_crosses_a_resolved_wait_and_replays_the_original_ask_answer() -> TestResult {
    let plan = plan()?;
    let seed = RecoveryFrameSeedBuilder::new()
        .with_workflow(&plan)
        .build(&success_events()?)?;
    assert_slot(&seed, 2, 42, Taint::Clean)?;
    assert_slot(&seed, 3, 97, Taint::Secret)?;
    assert_state(&seed, WAIT, RecoveredStepState::Succeeded)?;
    Ok(())
}

#[test]
fn frame_seed_crosses_a_failed_action_via_its_actual_handler() -> TestResult {
    let plan = plan()?;
    let (mut events, ticket) = prefix();
    events.insert(3, captured(3, SlotIdx::new(1), 87, Taint::Secret)?);
    for (event, new_seq) in events.iter_mut().skip(4).zip([4, 5]) {
        match event {
            JournalEvent::StepStarted { seq, .. }
            | JournalEvent::ActionScheduledTicket { seq, .. } => *seq = EventSeq::new(new_seq),
            _ => return Err("unexpected prefix row".into()),
        }
    }
    events.extend([
        JournalEvent::ActionFailedEvent {
            run: RUN,
            seq: EventSeq::new(6),
            step: ACTION,
            action: ticket.action,
            attempt: 1,
        },
        started_event(RUN, EventSeq::new(7), HANDLER),
        succeeded_event(RUN, EventSeq::new(8), HANDLER, SlotIdx::new(4)),
    ]);
    events.extend(after_wait_and_ask(9)?);
    let builder = RecoveryFrameSeedBuilder::new().with_workflow(&plan);
    let seed = builder.build(&events)?;
    assert_state(&seed, ACTION, RecoveredStepState::Failed)?;
    assert_slot(&seed, 1, 1, Taint::Clean)?;
    assert_slot(&seed, 4, 1, Taint::Clean)?;
    assert_slot(&seed, 3, 97, Taint::Secret)?;

    // A failure without proof that the compiled handler started cannot be
    // replayed as either a handler transition or an action success.
    events.retain(|event| event.seq() != EventSeq::new(7));
    assert_refuses(builder.build(&events), ACTION, "Do")?;
    Ok(())
}

fn assert_refuses(
    result: Result<RecoveryFrameSeed, RecoveryError>,
    blocked: StepIdx,
    kind: &str,
) -> TestResult {
    let reason = format!("replay blocked by non-deterministic {kind} step");
    check_condition!(
        matches!(&result, Err(RecoveryError::ReplayDivergence { step, detail })
        if *step == blocked && *detail == reason),
        "unexpected recovery result: {result:?}"
    );
    Ok(())
}

#[test]
fn frame_seed_does_not_invent_wait_or_answer_evidence() -> TestResult {
    let plan = plan()?;
    let builder = RecoveryFrameSeedBuilder::new().with_workflow(&plan);
    let events = success_events()?;
    for (remove, step, kind) in [
        (8, WAIT, "WaitUntil"),
        (10, ASK, "Ask"),
        (11, ASK, "Ask"),
        (12, ASK, "Ask"),
        (13, ASK, "Ask"),
    ] {
        let broken: Vec<_> = events
            .iter()
            .filter(|event| event.seq() != EventSeq::new(remove))
            .cloned()
            .collect();
        assert_refuses(builder.build(&broken), step, kind)?;
    }
    let mut wrong_attempt = events.clone();
    let Some(JournalEvent::WaitResolvedEvent { attempt, .. }) = wrong_attempt.get_mut(8) else {
        return Err("wait resolution absent".into());
    };
    *attempt = 2;
    assert_refuses(builder.build(&wrong_attempt), WAIT, "WaitUntil")?;
    let mut wrong_slot = events;
    let write = wrong_slot.get_mut(11).ok_or("answer write absent")?;
    *write = captured(11, SlotIdx::new(1), 97, Taint::Secret)?;
    assert_refuses(builder.build(&wrong_slot), ASK, "Ask")?;
    Ok(())
}
