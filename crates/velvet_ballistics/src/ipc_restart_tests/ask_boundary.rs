use super::*;
use vb_ipc::{IpcCommand, IpcPayload};
use vb_runtime::shard::AskTicket;
use vb_storage::JournalEvent;

const SOURCE: &str = "version: velvet-ballistics/v1
name: ipc_repeat_ask
when: {manual: {}}
vars: {prompt: 'repeat question'}
steps:
  - id: seed
    set: {output: base, value: '7'}
  - id: r
    repeat:
      max_attempts: 2
      steps:
        - id: answer
          ask: {prompt: '$vars.prompt'}
  - id: done
    finish: {result: '$step.r'}
";

#[derive(Clone, Copy)]
struct Boundary {
    run: RunId,
    step: StepIdx,
    slot: SlotIdx,
    seq: u64,
}

impl Boundary {
    fn answer(self, value: i64) -> TestResult<Vec<u8>> {
        self.answer_payload(self.slot_selector(), value, None)
    }

    fn answer_payload(
        self,
        selector: u64,
        value: i64,
        taint: Option<vb_core::Taint>,
    ) -> TestResult<Vec<u8>> {
        Ok(postcard::to_allocvec(&IpcPayload::AnswerAskBound {
            run_id: self.run,
            ticket: selector,
            boundary_seq: self.seq,
            answer: postcard::to_allocvec(&SlotValue::I64(value))?,
            taint,
        })?)
    }

    fn slot_selector(self) -> u64 {
        (1 << 16) | u64::from(self.slot.get())
    }
}

fn inspect(session: &mut RestartSession, run: RunId) -> TestResult<IpcResponse> {
    let query = postcard::to_allocvec(&IpcPayload::InspectPendingAsk { run_id: run })?;
    let (response, alive) = session.request(IpcCommand::InspectPendingAsk, 10, &query)?;
    check_condition!(alive);
    Ok(response)
}

fn pending(
    session: &mut RestartSession,
    run: RunId,
    step: StepIdx,
) -> TestResult<(Boundary, Vec<JournalEvent>, AskTicket)> {
    let boundary = await_pending(session, run)?;
    let ticket = session
        .runtime
        .lookup_pending_ask_ticket(run, step)
        .ok_or("missing runtime ticket")?;
    let events = session.service.journal.events_for_run_full(run)?;
    check_assert_eq!(
        (boundary.run, boundary.step, boundary.slot),
        (run, step, ticket.answer_slot())
    );
    check_assert_eq!(boundary.seq, ticket.boundary_seq().get());
    check_condition!(events.iter().any(|event| matches!(event,
        JournalEvent::AskScheduledEvent { run: scheduled_run, step: scheduled_step, seq, .. }
        if (*scheduled_run, *scheduled_step, seq.get()) == (run, step, boundary.seq)
    )));
    Ok((boundary, events, ticket))
}

fn await_pending(session: &mut RestartSession, run: RunId) -> TestResult<Boundary> {
    for _ in 0..32 {
        match inspect(session, run)? {
            IpcResponse::PendingAsk {
                run_id,
                ask_step,
                answer_slot,
                boundary_seq,
            } => {
                return Ok(Boundary {
                    run: RunId::new(run_id),
                    step: ask_step,
                    slot: answer_slot,
                    seq: boundary_seq,
                });
            }
            IpcResponse::NoPendingAsk => {}
            other => return Err(format!("unexpected pending Ask response: {other:?}").into()),
        }
    }
    Err("socket did not report pending Ask within 32 requests".into())
}

fn refuse(
    session: &mut RestartSession,
    payload: &[u8],
    correlation: u64,
    before: &[JournalEvent],
    ticket: AskTicket,
) -> TestResult {
    check_assert_eq!(
        session.request(IpcCommand::AnswerAsk, correlation, payload)?,
        (IpcResponse::BadRequest, true)
    );
    let after = session.service.journal.events_for_run_full(ticket.run())?;
    check_assert_eq!(after.as_slice(), before);
    check_assert_eq!(
        session
            .runtime
            .lookup_pending_ask_ticket(ticket.run(), ticket.ask_step()),
        Some(ticket)
    );
    Ok(())
}

fn legacy(boundary: Boundary, ticket: u64) -> TestResult<Vec<u8>> {
    Ok(postcard::to_allocvec(&IpcPayload::AnswerAsk {
        run_id: boundary.run,
        ticket,
        answer: postcard::to_allocvec(&SlotValue::I64(777))?,
        taint: None,
    })?)
}

fn open_repeat_ask(
    db: &std::path::Path,
    socket: &std::path::Path,
    run: RunId,
) -> TestResult<(RestartSession, StepIdx)> {
    let mut session = RestartSession::open(db, socket)?;
    let workflow = vb_compile::compile_workflow(SOURCE.as_bytes())?;
    let step = workflow
        .to_parts()
        .nodes
        .iter()
        .find_map(|node| matches!(node.kind, CompiledNodeKind::Ask { .. }).then_some(node.id))
        .ok_or("compiled repeat has no Ask")?;
    vb_storage::submit_artifact(
        &session.service.journal,
        &workflow,
        vb_core::RuntimePolicy::Strict,
    )?;
    check_assert_eq!(inspect(&mut session, run)?, IpcResponse::NoPendingAsk);
    let bytes = ask_submission_payload(IpcCommand::SubmitRun, run, &workflow, Vec::new())?;
    check_assert_eq!(
        session.request(IpcCommand::SubmitRun, 1, &bytes)?,
        (IpcResponse::AcceptedRun { run_id: run.get() }, true)
    );
    Ok((session, step))
}

fn queue_without_tick(
    session: &mut RestartSession,
    run: RunId,
    payload: &[u8],
    correlation: u64,
) -> TestResult {
    let response = session.request_with_turn::<IpcResponse>(
        IpcCommand::AnswerAsk,
        correlation,
        payload,
        |session| {
            Ok(session
                .server
                .poll_once(&mut session.runtime, Some(Duration::from_millis(5)))?)
        },
    )?;
    check_assert_eq!(
        response,
        (IpcResponse::AcceptedRun { run_id: run.get() }, true)
    );
    Ok(())
}

#[test]
fn socket_queued_duplicate_ask_does_not_abort_or_answer_next_iteration() -> TestResult {
    let dir = tempfile::Builder::new().prefix("s").tempdir()?;
    let run = RunId::new(58);
    let (mut session, step) = open_repeat_ask(
        &dir.path().join("journal"),
        &dir.path().join("ipc.sock"),
        run,
    )?;
    let (first, prefix, ticket) = pending(&mut session, run, step)?;
    queue_without_tick(&mut session, run, &first.answer(41)?, 2)?;
    let answer_by_step = first.answer_payload(u64::from(step.get()), 777, None)?;
    queue_without_tick(&mut session, run, &answer_by_step, 3)?;
    check_assert_eq!(
        session
            .runtime
            .pending_boundary_snapshot(0)
            .command_queue_depth(),
        2
    );
    check_assert_eq!(session.service.journal.events_for_run_full(run)?, prefix);
    check_assert_eq!(
        session.runtime.current_pending_ask_ticket(run),
        Some(ticket)
    );

    check_condition!(session.turn()?);
    let before_duplicate = session.service.journal.events_for_run_full(run)?;
    let pending_before_duplicate = session.runtime.current_pending_ask_ticket(run);
    check_condition!(session.turn()?);
    check_assert_eq!(
        session.service.journal.events_for_run_full(run)?,
        before_duplicate
    );
    check_assert_eq!(
        session.runtime.current_pending_ask_ticket(run),
        pending_before_duplicate
    );
    check_assert_eq!(
        session
            .runtime
            .pending_boundary_snapshot(0)
            .command_queue_depth(),
        0
    );
    let (second, history, _) = pending(&mut session, run, step)?;
    check_assert_eq!(second.slot, first.slot);
    check_condition!(second.seq > first.seq && history.starts_with(&prefix));
    check_assert_eq!(
        history
            .iter()
            .filter(|event| matches!(event, JournalEvent::AskAnsweredEvent { .. }))
            .count(),
        1
    );
    check_assert_eq!(
        session.request(IpcCommand::AnswerAsk, 4, &second.answer(42)?)?,
        (IpcResponse::AcceptedRun { run_id: run.get() }, true)
    );
    finish_repeat_ask(&mut session, run, &history, second)
}

#[test]
fn socket_rejects_disallowed_ask_taint_before_queueing() -> TestResult {
    let dir = tempfile::Builder::new().prefix("s").tempdir()?;
    let run = RunId::new(59);
    let (mut session, step) = open_repeat_ask(
        &dir.path().join("journal"),
        &dir.path().join("ipc.sock"),
        run,
    )?;
    let (first, prefix, ticket) = pending(&mut session, run, step)?;
    check_assert_eq!(
        session.request(
            IpcCommand::AnswerAsk,
            2,
            &first.answer_payload(first.slot_selector(), 41, Some(vb_core::Taint::Secret))?,
        )?,
        (
            IpcResponse::RuntimeError {
                message: String::from(
                    "secret-tainted answer payload is not allowed by resource contract"
                ),
            },
            true,
        )
    );
    check_assert_eq!(session.service.journal.events_for_run_full(run)?, prefix);
    check_assert_eq!(
        session.runtime.current_pending_ask_ticket(run),
        Some(ticket)
    );
    check_assert_eq!(
        session
            .runtime
            .pending_boundary_snapshot(0)
            .command_queue_depth(),
        0
    );
    Ok(())
}

fn lose_reply(
    session: &mut RestartSession,
    socket: &std::path::Path,
    first: Boundary,
    bytes: &[u8],
    correlation: u64,
) -> TestResult {
    session.write_request(IpcCommand::AnswerAsk, correlation, bytes.len(), bytes)?;
    for _ in 0..32 {
        check_condition!(session.turn()?);
        if session
            .runtime
            .lookup_pending_ask_ticket(first.run, first.step)
            .is_some_and(|pending| pending.boundary_seq().get() > first.seq)
        {
            session.client = RestartSession::connect(socket)?;
            return Ok(());
        }
    }
    Err("second Ask not reached before discarding the first response".into())
}

fn assert_finished(events: &[JournalEvent], ticket: Boundary) -> TestResult {
    let answered: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            JournalEvent::AskAnsweredEvent { run, step, seq, .. } => Some((*run, *step, seq.get())),
            _ => None,
        })
        .collect();
    let [(run1, step1, seq1), (run2, step2, seq2)] = answered.as_slice() else {
        return Err("expected exactly two accepted answers".into());
    };
    check_assert_eq!(
        (*run1, *step1, *run2, *step2),
        (ticket.run, ticket.step, ticket.run, ticket.step)
    );
    check_condition!(*seq1 < ticket.seq && ticket.seq < *seq2);
    let mut writes = Vec::new();
    for event in events {
        if let JournalEvent::SlotWrittenEvent {
            seq,
            slot,
            value: Some(bytes),
            ..
        } = event
            && *slot == ticket.slot
        {
            writes.push((seq.get(), postcard::from_bytes::<SlotValue>(bytes)?));
        }
    }
    check_condition!(
        writes
            .iter()
            .any(|(seq, value)| *seq < ticket.seq && *value == SlotValue::I64(41))
    );
    check_condition!(
        writes
            .iter()
            .any(|(seq, value)| *seq > ticket.seq && *value == SlotValue::I64(42))
    );
    let Some(JournalEvent::RunFinished { run, result, .. }) = events.last() else {
        return Err("missing terminal result after fresh answer".into());
    };
    check_assert_eq!(*run, ticket.run);
    let result_bytes = events
        .iter()
        .rev()
        .find_map(|event| match event {
            JournalEvent::SlotWrittenEvent { slot, value, .. } if slot == result => Some(value),
            _ => None,
        })
        .and_then(Option::as_deref)
        .ok_or("missing terminal result slot write")?;
    check_assert_eq!(
        postcard::from_bytes::<SlotValue>(result_bytes)?,
        SlotValue::I64(42)
    );
    Ok(())
}

pub(super) fn replay_ask_row(
    second_kind: &str,
    order: &str,
    expected: super::authority_model::Expected<'_>,
) -> TestResult {
    let dir = tempfile::tempdir()?;
    let run = RunId::new(83);
    let (mut session, step) = open_repeat_ask(&dir.path().join("j"), &dir.path().join("s"), run)?;
    let (first, prefix, _) = pending(&mut session, run, step)?;
    let old = first.answer(41)?;
    let first_response =
        super::authority_model::receive(&mut session, run, IpcCommand::AnswerAsk, &old)?;
    let bytes = match second_kind {
        "Ask" => old,
        "Legacy" => legacy(first, first.slot_selector())?,
        _ => return Err("invalid second Ask request".into()),
    };
    if order == "Late" {
        check_condition!(session.turn()?);
        let (next, _, _) = pending(&mut session, run, step)?;
        check_condition!(next.seq > first.seq);
    }
    let second_response =
        super::authority_model::receive(&mut session, run, IpcCommand::AnswerAsk, &bytes)?;
    check_assert_eq!([first_response, second_response], expected.admissions);
    for _ in 0..4 {
        check_condition!(session.turn()?);
    }
    let (current, events, _) = pending(&mut session, run, step)?;
    let suffix = events
        .strip_prefix(prefix.as_slice())
        .ok_or("changed Ask prefix")?;
    let answers = suffix
        .iter()
        .filter(|e| matches!(e, JournalEvent::AskAnsweredEvent { .. }))
        .count();
    check_assert_eq!(answers, 1);
    check_condition!(current.seq > first.seq);
    check_condition!(suffix.iter().any(|e| matches!(e, JournalEvent::SlotWrittenEvent {slot, value: Some(v), ..} if *slot == first.slot && postcard::from_bytes::<SlotValue>(v) == Ok(SlotValue::I64(41)))));
    check_assert_eq!(
        session.request(IpcCommand::Health, 9, &[])?,
        (IpcResponse::Healthy, true)
    );
    check_assert_eq!(["Ask", "2", "Healthy"], expected.terminal);
    Ok(())
}

#[test]
fn socket_lost_ask_ack_cannot_answer_next_iteration() -> TestResult {
    let dir = tempfile::Builder::new().prefix("s").tempdir()?;
    let socket = dir.path().join("ipc.sock");
    let run = RunId::new(57);
    let (mut session, step) = open_repeat_ask(&dir.path().join("journal"), &socket, run)?;

    let (first, prefix, original) = pending(&mut session, run, step)?;
    let slot_legacy = legacy(first, first.slot_selector())?;
    let step_legacy = legacy(first, u64::from(step.get()))?;
    refuse(&mut session, &slot_legacy, 2, &prefix, original)?;
    refuse(&mut session, &step_legacy, 3, &prefix, original)?;
    let answer = first.answer(41)?;
    let correlation = 11;
    lose_reply(&mut session, &socket, first, &answer, correlation)?;

    let (second, history, current) = pending(&mut session, run, step)?;
    check_assert_eq!(
        (second.run, second.step, second.slot),
        (first.run, first.step, first.slot)
    );
    check_condition!(second.seq > first.seq && history.starts_with(&prefix));
    refuse(&mut session, &answer, correlation, &history, current)?;
    refuse(&mut session, &slot_legacy, 12, &history, current)?;
    refuse(&mut session, &step_legacy, 13, &history, current)?;
    check_assert_eq!(
        session.request(IpcCommand::AnswerAsk, 14, &second.answer(42)?)?,
        (IpcResponse::AcceptedRun { run_id: run.get() }, true)
    );
    finish_repeat_ask(&mut session, run, &history, second)
}

fn finish_repeat_ask(
    session: &mut RestartSession,
    run: RunId,
    history: &[JournalEvent],
    second: Boundary,
) -> TestResult {
    for _ in 0..32 {
        if session.runtime.counters_snapshot().runs_completed == 1 {
            break;
        }
        check_condition!(session.turn()?);
    }
    check_assert_eq!(inspect(session, run)?, IpcResponse::NoPendingAsk);
    let events = session.service.journal.events_for_run_full(run)?;
    check_condition!(events.starts_with(history));
    assert_finished(&events, second)
}
