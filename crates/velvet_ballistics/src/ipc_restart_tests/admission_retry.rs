use super::*;
use std::path::Path;
use vb_core::{CompiledInputConstraint, CompiledInputSlot, CompiledWorkflow, InputSlotKind};
use vb_ipc::IpcCommand;
use vb_storage::{FjallJournal, JournalEvent, RunInputsRecord};

#[derive(Debug, PartialEq, serde::Deserialize)]
enum V1Response {
    AcceptedRun { run_id: u64 },
    Healthy,
    ShuttingDown,
    TraceCount { count: u32 },
    Events { events: Vec<vb_ipc::IpcTraceEvent> },
    Inspected { run_id: u64 },
    BadRequest,
    PayloadError { diagnostic: u16, message: String },
    CommandPayloadMismatch,
    WorkflowResolutionRequired,
    WorkflowResolutionUnsupported,
    WorkflowDigestMismatch,
    CountOutOfRange { actual: usize, limit: u32 },
    FrameError { message: String },
    RuntimeError { message: String },
}

fn open_one_slot(dir: &Path) -> TestResult<RestartSession> {
    RestartSession::open_with(
        &dir.join("journal"),
        &dir.join("ipc.sock"),
        vb_runtime::shard::ShardConfig {
            max_active_runs: 1,
            ..Default::default()
        },
        vb_storage::StorageLimits::DEFAULT,
    )
}

fn install_ask(journal: &FjallJournal) -> TestResult<CompiledWorkflow> {
    let workflow = scalar_ask_with_slots(
        3,
        Box::from([CompiledInputSlot {
            slot: SlotIdx::new(2),
            kind: InputSlotKind::I64,
            constraint: CompiledInputConstraint::required(),
        }]),
    )?;
    vb_storage::submit_artifact(journal, &workflow, vb_core::RuntimePolicy::Strict)?;
    Ok(workflow)
}

fn submit_bytes(
    command: IpcCommand,
    run: RunId,
    workflow: &CompiledWorkflow,
    value: i64,
) -> TestResult<Vec<u8>> {
    let values: &[SlotValue] = &[SlotValue::I64(value)];
    let input = postcard::to_allocvec(&values)?;
    ask_submission_payload(command, run, workflow, input)
}

fn assert_absent(journal: &FjallJournal, run: RunId) -> TestResult {
    check_condition!(journal.events_for_run_full(run)?.is_empty());
    check_condition!(journal.run_header(run)?.is_none());
    check_condition!(journal.run_inputs(run)?.is_none());
    Ok(())
}

type Admission = (Vec<JournalEvent>, RunInputsRecord);

fn admission(journal: &FjallJournal, run: RunId) -> TestResult<Admission> {
    Ok((
        journal.events_for_run_full(run)?,
        journal.run_inputs(run)?.ok_or("missing retained inputs")?,
    ))
}

fn assert_open_admission(
    (events, inputs): &Admission,
    run: RunId,
    workflow: &CompiledWorkflow,
    value: i64,
) -> TestResult {
    assert_open_ask_history(events);
    let mut accepted = events.iter().filter_map(|event| match event {
        JournalEvent::RunAccepted { run, seq, workflow } => Some((*run, *seq, *workflow)),
        _ => None,
    });
    check_assert_eq!(
        accepted.next(),
        Some((run, vb_storage::EventSeq::ZERO, workflow.digest()))
    );
    check_assert_eq!(accepted.next(), None);
    check_assert_eq!(inputs.run(), run);
    check_assert_eq!(inputs.workflow_digest(), workflow.digest());
    check_assert_eq!(inputs.inputs(), &[(SlotIdx::new(2), SlotValue::I64(value))]);
    Ok(())
}

fn assert_accepted(
    session: &mut RestartSession,
    command: IpcCommand,
    run: RunId,
    bytes: &[u8],
) -> TestResult {
    check_assert_eq!(
        session.request(command, 2, bytes)?,
        (IpcResponse::AcceptedRun { run_id: run.get() }, true)
    );
    Ok(())
}

fn assert_healthy(session: &mut RestartSession) -> TestResult {
    check_assert_eq!(
        session.request(IpcCommand::Health, 4, &[])?,
        (IpcResponse::Healthy, true)
    );
    Ok(())
}

fn assert_v1_refusal(
    session: &mut RestartSession,
    command: IpcCommand,
    bytes: &[u8],
    prefix: &str,
) -> TestResult {
    let (response, alive) =
        session.request_with_turn::<V1Response>(command, 3, bytes, RestartSession::turn)?;
    let V1Response::RuntimeError { message } = response else {
        return Err(format!("{command:?}: expected v1 RuntimeError, got {response:?}").into());
    };
    check_condition!(
        message
            .strip_prefix(prefix)
            .is_some_and(|text| !text.trim().is_empty()),
        "{message:?} lacks {prefix:?} and a diagnostic message"
    );
    check_condition!(alive);
    assert_healthy(session)
}

#[test]
fn incomplete_submit_disconnect_leaves_nothing_and_complete_retry_is_admitted_once() -> TestResult {
    for command in [IpcCommand::SubmitRun, IpcCommand::SubmitRunInline] {
        let dir = tempfile::Builder::new().prefix("s").tempdir()?;
        let mut session = open_one_slot(dir.path())?;
        let workflow = install_ask(&session.service.journal)?;
        let a = RunId::new(91);
        let bytes = submit_bytes(command, a, &workflow, 1234)?;

        let (_, prefix) = bytes.split_last().ok_or("empty submit payload")?;
        session.write_request(command, 1, bytes.len(), prefix)?;
        check_condition!(session.turn()?);
        session.client.shutdown(std::net::Shutdown::Both)?;
        session.client = RestartSession::connect(&dir.path().join("ipc.sock"))?;
        assert_healthy(&mut session)?;
        assert_absent(&session.service.journal, a)?;

        assert_accepted(&mut session, command, a, &bytes)?;
        drop(session);
        let reopened = open_one_slot(dir.path())?;
        let admitted = admission(&reopened.service.journal, a)?;
        assert_open_admission(&admitted, a, &workflow, 1234)?;
    }
    Ok(())
}

fn lose_ack_and_cancel(
    session: &mut RestartSession,
    socket: &Path,
    command: IpcCommand,
    a: RunId,
    workflow: &CompiledWorkflow,
    bytes: &[u8],
) -> TestResult<Admission> {
    session.write_request(command, 1, bytes.len(), bytes)?;
    for _ in 0..32 {
        check_condition!(session.turn()?);
        if session.service.journal.run_inputs(a)?.is_some() {
            break;
        }
    }
    let original = admission(&session.service.journal, a)?;
    assert_open_admission(&original, a, workflow, 1234)?;
    session.client = RestartSession::connect(socket)?;
    assert_v1_refusal(session, command, bytes, "0x2004: ")?;
    check_assert_eq!(admission(&session.service.journal, a)?, original);

    let cancel = postcard::to_allocvec(&vb_ipc::IpcPayload::CancelRun { run_id: a })?;
    assert_accepted(session, IpcCommand::CancelRun, a, &cancel)?;
    let terminal = admission(&session.service.journal, a)?;
    check_condition!(terminal.0.starts_with(&original.0));
    check_condition!(
        matches!(terminal.0.last(), Some(JournalEvent::RunCancelled { run, .. }) if *run == a)
    );
    check_assert_eq!(terminal.1, original.1);
    Ok(terminal)
}

#[test]
fn lost_submit_ack_retry_after_reopen_distinguishes_terminal_identity_from_capacity() -> TestResult
{
    for command in [IpcCommand::SubmitRun, IpcCommand::SubmitRunInline] {
        let dir = tempfile::Builder::new().prefix("s").tempdir()?;
        let mut session = open_one_slot(dir.path())?;
        let workflow = install_ask(&session.service.journal)?;
        let (a, b, c) = (RunId::new(91), RunId::new(92), RunId::new(93));
        let bytes = submit_bytes(command, a, &workflow, 1234)?;
        let terminal = lose_ack_and_cancel(
            &mut session,
            &dir.path().join("ipc.sock"),
            command,
            a,
            &workflow,
            &bytes,
        )?;
        drop(session);

        let mut session = open_one_slot(dir.path())?;
        session.resolver.available_names = recover_startup(
            &session.service,
            &mut session.runtime,
            STARTUP_HEADER_SCAN_LIMIT,
        )?
        .available_names;
        check_assert_eq!(admission(&session.service.journal, a)?, terminal);
        let b_bytes = submit_bytes(command, b, &workflow, -56)?;
        assert_accepted(&mut session, command, b, &b_bytes)?;
        let pending = admission(&session.service.journal, b)?;
        assert_open_admission(&pending, b, &workflow, -56)?;
        assert_absent(&session.service.journal, c)?;

        assert_v1_refusal(&mut session, command, &bytes, "0x2004: ")?;
        let c_bytes = submit_bytes(command, c, &workflow, 1234)?;
        assert_v1_refusal(&mut session, command, &c_bytes, "0x2003: ")?;
        check_condition!(
            session
                .runtime
                .lookup_pending_ask_ticket(b, StepIdx::new(1))
                .is_some()
        );
        drop(session);
        let reopened = open_one_slot(dir.path())?;
        check_assert_eq!(admission(&reopened.service.journal, a)?, terminal);
        check_assert_eq!(admission(&reopened.service.journal, b)?, pending);
        assert_absent(&reopened.service.journal, c)?;
    }
    Ok(())
}
