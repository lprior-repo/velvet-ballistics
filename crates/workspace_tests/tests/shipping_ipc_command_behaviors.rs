#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq, try_assert_ne};

#[allow(dead_code)]
#[path = "artifact_evidence_support/mod.rs"]
mod artifact_fixture;

#[path = "shipping_ipc_command_behaviors/action_authority.rs"]
mod action_authority;
#[path = "shipping_ipc_command_behaviors/batch.rs"]
mod batch;

use std::{
    io::{Read, Write},
    num::NonZeroUsize,
    path::Path,
    sync::Arc,
    time::Duration,
};
use vb_core::{
    ActionTicket, CompiledWorkflow, RunId, RuntimePolicy, SlotIdx, SlotValue, StepIdx, Taint,
    capability::CapabilitySet,
};
use vb_ipc::server::{IpcResponse, IpcServer};
use vb_ipc::{
    IPC_HEADER_LEN, IpcActionOutputPayload, IpcCommand, IpcFrameHeader, IpcPayload, MaxPayloadBytes,
};
use vb_runtime::{journal::StorageRuntimeJournal, runtime::Runtime, shard::ShardConfig};
use vb_storage::{FjallJournal, JournalEvent};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn open(path: &Path) -> TestResult<(Arc<FjallJournal>, Runtime)> {
    let journal = Arc::new(FjallJournal::open(path, None)?);
    let runtime = Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Strict,
            step_budget_per_tick: 16,
            ..ShardConfig::default()
        },
        StorageRuntimeJournal::shared_strict(Arc::clone(&journal)),
    )?;
    Ok((journal, runtime))
}

fn submit_pending(runtime: &Runtime, journal: &FjallJournal, run: RunId) -> TestResult {
    submit_workflow(runtime, journal, run, artifact_fixture::action_workflow()?)
}

fn submit_workflow(
    runtime: &Runtime,
    journal: &FjallJournal,
    run: RunId,
    workflow: CompiledWorkflow,
) -> TestResult {
    let mut contract = artifact_fixture::contract()?;
    contract.side_effect = vb_core::SideEffect::None;
    contract.idempotency = vb_core::Idempotency::DeterministicPure;
    contract.retry_safety = vb_core::RetrySafety::Safe;
    let contracts = Box::from([contract]);
    vb_storage::submit_artifact_with_contracts(
        journal,
        &workflow,
        RuntimePolicy::Strict,
        &contracts,
    )?;
    runtime.submit_direct_with_grants_and_contracts(
        run,
        workflow,
        CapabilitySet::empty(),
        contracts,
    )?;
    Ok(())
}

fn tick_pending(runtime: &mut Runtime, run: RunId) -> TestResult<ActionTicket> {
    tick_pending_at(runtime, run, StepIdx::new(1))
}

fn tick_pending_at(runtime: &mut Runtime, run: RunId, step: StepIdx) -> TestResult<ActionTicket> {
    for _ in 0..12 {
        runtime.tick_all()?;
        if let Some(ticket) = runtime.lookup_pending_action_ticket(run, u64::from(step.get())) {
            return Ok(ticket);
        }
    }
    Err(format!("run {run:?} did not reach pending Do").into())
}

fn wire(
    server: &mut IpcServer,
    runtime: &mut Runtime,
    path: &Path,
    command: IpcCommand,
    correlation: u64,
    payload: &[u8],
) -> TestResult<IpcResponse> {
    let mut stream = std::os::unix::net::UnixStream::connect(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let length = u32::try_from(payload.len())?;
    let header = IpcFrameHeader::new(command, 0, correlation, length);
    stream.write_all(&header.encode()?)?;
    stream.write_all(payload)?;
    for _ in 0..8 {
        server.poll_once(runtime, Some(Duration::ZERO))?;
    }
    let mut header_bytes = [0; IPC_HEADER_LEN];
    stream.read_exact(&mut header_bytes)?;
    let response_header = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT)?;
    try_assert_eq!(response_header.command, command)?;
    try_assert_eq!(response_header.correlation, correlation)?;
    let mut response_bytes = vec![0; usize::try_from(response_header.payload_len)?];
    stream.read_exact(&mut response_bytes)?;
    Ok(postcard::from_bytes(&response_bytes)?)
}

fn request(
    server: &mut IpcServer,
    runtime: &mut Runtime,
    path: &Path,
    command: IpcCommand,
    correlation: u64,
    payload: IpcPayload,
) -> TestResult<IpcResponse> {
    wire(
        server,
        runtime,
        path,
        command,
        correlation,
        &postcard::to_allocvec(&payload)?,
    )
}

type JournalRows = Vec<(String, Vec<u8>, Vec<u8>)>;

fn raw_rows(path: &Path) -> TestResult<JournalRows> {
    let db = fjall::Database::builder(path).open()?;
    let mut rows = Vec::new();
    for name in FjallJournal::declared_keyspaces() {
        let keyspace = db.keyspace(name, fjall::KeyspaceCreateOptions::default)?;
        for entry in keyspace.iter() {
            let (key, value) = entry.into_inner()?;
            rows.push((name.to_owned(), key.to_vec(), value.to_vec()));
        }
    }
    Ok(rows)
}

fn unchanged_after(
    runtime: &Runtime,
    journal: &FjallJournal,
    run: RunId,
    before_events: &[JournalEvent],
    before_state: &vb_runtime::shard::types::RunState,
    before_pending: &vb_runtime::runtime::RuntimePendingBoundarySnapshot,
) -> TestResult {
    try_assert_eq!(journal.events_for_run_full(run)?, before_events)?;
    try_assert_eq!(runtime.inspect_run_state(run)?, before_state)?;
    try_assert_eq!(&runtime.pending_boundary_snapshot(16), before_pending)?;
    Ok(())
}

fn reopen_unchanged(
    runtime: Runtime,
    journal: Arc<FjallJournal>,
    db: &Path,
    rows: &[(String, Vec<u8>, Vec<u8>)],
    runs: &[RunId],
) -> TestResult<(Arc<FjallJournal>, Runtime)> {
    drop(runtime);
    drop(journal);
    try_assert_eq!(raw_rows(db)?, rows)?;
    let (journal, mut runtime) = open(db)?;
    for run in runs {
        runtime.recover_and_resume(*run)?;
    }
    for run in runs {
        tick_pending(&mut runtime, *run)?;
    }
    Ok((journal, runtime))
}

fn events(journal: &FjallJournal, run: RunId) -> TestResult<Vec<JournalEvent>> {
    Ok(journal.events_for_run_full(run)?)
}

fn socket(dir: &Path) -> TestResult<(IpcServer, std::path::PathBuf)> {
    let path = dir.join("cmd.sock");
    ensure!(
        path.as_os_str().len() < 108,
        "Unix socket path exceeds sun_path"
    )?;
    Ok((IpcServer::bind(&path)?, path))
}

#[test]
fn complete_action_over_socket_persists_exact_numeric_outcome_after_cold_pending_recovery()
-> TestResult {
    let dir = tempfile::tempdir()?;
    let run = RunId::new(6106);
    let (journal, mut runtime) = open(dir.path())?;
    submit_pending(&runtime, &journal, run)?;
    let ticket = tick_pending(&mut runtime, run)?;
    try_assert_eq!(ticket.run_attempt, 1)?;
    try_assert_eq!(ticket.step, StepIdx::new(1))?;
    drop(runtime);
    drop(journal);
    let (journal, mut runtime) = open(dir.path())?;
    runtime.recover_and_resume(run)?;
    let recovered = tick_pending(&mut runtime, run)?;
    try_assert_eq!(recovered, ticket)?;
    let (mut server, path) = socket(dir.path())?;
    let output = postcard::to_allocvec(&IpcActionOutputPayload {
        output_slot: SlotIdx::new(1),
        value: SlotValue::I64(42),
        taint: Taint::Clean,
    })?;
    let response = request(
        &mut server,
        &mut runtime,
        &path,
        IpcCommand::CompleteAction,
        61061,
        IpcPayload::CompleteActionTicket {
            ticket,
            output: output.clone(),
        },
    )?;
    try_assert_eq!(response, IpcResponse::AcceptedRun { run_id: run.get() })?;
    for _ in 0..8 {
        runtime.tick_all()?;
    }
    let recorded = events(&journal, run)?;
    let completed: Vec<_> = recorded
        .iter()
        .filter_map(|event| match event {
            JournalEvent::ActionCompletedEnvelope {
                ticket: actual,
                output,
                value,
                taint,
                ..
            } => Some((actual, output, value, taint)),
            _ => None,
        })
        .collect();
    try_assert_eq!(completed.len(), 1)?;
    let first = completed
        .first()
        .ok_or("expected one ActionCompletedEnvelope")?;
    try_assert_eq!(first.0, &ticket)?;
    try_assert_eq!(first.1, &SlotIdx::new(1))?;
    try_assert_eq!(
        postcard::from_bytes::<SlotValue>(first.2)?,
        SlotValue::I64(42)
    )?;
    try_assert_eq!(first.3, &Taint::Clean)?;
    try_assert_eq!(recorded.iter().filter(|event| matches!(event, JournalEvent::RunFinished { run: r, result, attempt: 1, .. } if *r == run && *result == SlotIdx::new(1))).count(), 1)?;
    try_assert_eq!(runtime.lookup_pending_action_ticket(run, 1), None)?;
    let completed_pending = runtime.pending_boundary_snapshot(16);
    try_assert_eq!(
        request(
            &mut server,
            &mut runtime,
            &path,
            IpcCommand::CompleteAction,
            61062,
            IpcPayload::CompleteActionTicket {
                ticket,
                output: output.clone(),
            }
        )?,
        IpcResponse::BadRequest
    )?;
    try_assert_eq!(events(&journal, run)?, recorded)?;
    try_assert_eq!(runtime.pending_boundary_snapshot(16), completed_pending)?;
    ensure!(matches!(
        runtime.inspect_run_state(run),
        Err(vb_runtime::RuntimeError::RunNotFound)
    ))?;
    drop(runtime);
    drop(journal);
    let terminal_rows = raw_rows(dir.path())?;
    let (journal, mut runtime) = open(dir.path())?;
    try_assert_eq!(
        request(
            &mut server,
            &mut runtime,
            &path,
            IpcCommand::CompleteAction,
            61063,
            IpcPayload::CompleteActionTicket { ticket, output }
        )?,
        IpcResponse::BadRequest
    )?;
    try_assert_eq!(events(&journal, run)?, recorded)?;
    try_assert_eq!(runtime.lookup_pending_action_ticket(run, 1), None)?;
    drop(runtime);
    drop(journal);
    try_assert_eq!(raw_rows(dir.path())?, terminal_rows)?;
    Ok(())
}

#[test]
fn fail_action_over_socket_records_nonretryable_terminal_failure() -> TestResult {
    let dir = tempfile::tempdir()?;
    let run = RunId::new(6107);
    let (journal, mut runtime) = open(dir.path())?;
    submit_pending(&runtime, &journal, run)?;
    let ticket = tick_pending(&mut runtime, run)?;
    let (mut server, path) = socket(dir.path())?;
    let response = request(
        &mut server,
        &mut runtime,
        &path,
        IpcCommand::FailAction,
        61071,
        IpcPayload::FailActionTicket {
            ticket,
            error: b"failure".to_vec(),
        },
    )?;
    try_assert_eq!(response, IpcResponse::AcceptedRun { run_id: run.get() })?;
    for _ in 0..8 {
        runtime.tick_all()?;
    }
    let recorded = events(&journal, run)?;
    try_assert_eq!(recorded.iter().filter(|event| matches!(event, JournalEvent::ActionFailedEvent { run: r, step, action, attempt: 1, .. } if *r == run && *step == ticket.step && *action == ticket.action)).count(), 1)?;
    try_assert_eq!(
        recorded
            .iter()
            .filter(
                |event| matches!(event, JournalEvent::RunFailedEvent { run: r, .. } if *r == run)
            )
            .count(),
        1
    )?;
    try_assert_eq!(recorded.iter().filter(|event| matches!(event, JournalEvent::RetryTimerScheduled { run: r, .. } if *r == run)).count(), 0)?;
    let trace = runtime.drain_trace();
    try_assert_eq!(trace.iter().filter(|event| matches!(event, vb_runtime::trace::TraceEvent::ActionFailed { run: r, step, code: vb_core::action::ActionFailureCode::Unknown } if *r == run && *step == ticket.step)).count(), 1)?;
    try_assert_eq!(trace.iter().filter(|event| matches!(event, vb_runtime::trace::TraceEvent::RunFailed { run: r } if *r == run)).count(), 1)?;
    try_assert_eq!(runtime.lookup_pending_action_ticket(run, 1), None)?;
    Ok(())
}

#[test]
fn inspect_cancel_and_invalid_action_commands_preserve_or_transition_durable_state() -> TestResult {
    let dir = tempfile::tempdir()?;
    let (journal, mut runtime) = open(dir.path())?;
    let target = RunId::new(7107);
    let control = RunId::new(7108);
    submit_pending(&runtime, &journal, target)?;
    submit_pending(&runtime, &journal, control)?;
    let ticket = tick_pending(&mut runtime, target)?;
    let control_ticket = tick_pending(&mut runtime, control)?;
    drop(runtime);
    drop(journal);
    let before_rows = raw_rows(dir.path())?;
    let (journal, mut runtime) = open(dir.path())?;
    runtime.recover_and_resume(target)?;
    runtime.recover_and_resume(control)?;
    tick_pending(&mut runtime, target)?;
    tick_pending(&mut runtime, control)?;
    try_assert_eq!(
        runtime.lookup_pending_action_ticket(target, 1),
        Some(ticket)
    )?;
    try_assert_eq!(
        runtime.lookup_pending_action_ticket(control, 1),
        Some(control_ticket)
    )?;
    let (mut server, path) = socket(dir.path())?;
    let before_events = events(&journal, target)?;
    let before_state = runtime.inspect_run_state(target)?.clone();
    let control_events = events(&journal, control)?;
    let control_state = runtime.inspect_run_state(control)?.clone();
    let before_pending = runtime.pending_boundary_snapshot(16);
    try_assert_eq!(
        request(
            &mut server,
            &mut runtime,
            &path,
            IpcCommand::InspectRun,
            71071,
            IpcPayload::InspectRun { run_id: target }
        )?,
        IpcResponse::Inspected {
            run_id: target.get()
        }
    )?;
    unchanged_after(
        &runtime,
        &journal,
        target,
        &before_events,
        &before_state,
        &before_pending,
    )?;
    let (new_journal, new_runtime) = reopen_unchanged(
        runtime,
        journal,
        dir.path(),
        &before_rows,
        &[target, control],
    )?;
    let (mut journal, mut runtime) = (new_journal, new_runtime);
    let output = postcard::to_allocvec(&IpcActionOutputPayload {
        output_slot: SlotIdx::new(1),
        value: SlotValue::I64(42),
        taint: Taint::Clean,
    })?;
    for (index, payload) in [
        IpcPayload::CompleteActionTicket {
            ticket: ActionTicket {
                fencing_token: 0,
                ..ticket
            },
            output: output.clone(),
        },
        IpcPayload::FailActionTicket {
            ticket: ActionTicket {
                run: RunId::new(9999),
                ..ticket
            },
            error: b"foreign".to_vec(),
        },
        IpcPayload::CompleteActionTicket {
            ticket,
            output: vec![0xff],
        },
        IpcPayload::FailActionTicket {
            ticket: ActionTicket {
                step: StepIdx::new(2),
                ..ticket
            },
            error: b"wrong-step".to_vec(),
        },
        IpcPayload::InspectRun {
            run_id: RunId::new(9999),
        },
        IpcPayload::CompleteActionTicket {
            ticket,
            output: postcard::to_allocvec(&IpcActionOutputPayload {
                output_slot: SlotIdx::new(0),
                value: SlotValue::I64(42),
                taint: Taint::Clean,
            })?,
        },
        IpcPayload::CompleteActionTicket {
            ticket: ActionTicket {
                run: RunId::new(9999),
                ..ticket
            },
            output: output.clone(),
        },
    ]
    .into_iter()
    .enumerate()
    {
        let command = match payload {
            IpcPayload::FailActionTicket { .. } => IpcCommand::FailAction,
            IpcPayload::InspectRun { .. } => IpcCommand::InspectRun,
            _ => IpcCommand::CompleteAction,
        };
        let response = request(
            &mut server,
            &mut runtime,
            &path,
            command,
            71100_u64
                .checked_add(u64::try_from(index)?)
                .ok_or("correlation overflow")?,
            payload,
        )?;
        let expected = match index {
            2 => IpcResponse::PayloadError {
                diagnostic: vb_ipc::IpcError::PayloadDecodeFailed
                    .diagnostic_code()
                    .code(),
                message: vb_ipc::IpcError::PayloadDecodeFailed.to_string(),
            },
            4 => IpcResponse::RuntimeError {
                message: String::from("run not found"),
            },
            5 => IpcResponse::RuntimeError {
                message: String::from("invalid action completion"),
            },
            _ => IpcResponse::BadRequest,
        };
        try_assert_eq!(response, expected)?;
        unchanged_after(
            &runtime,
            &journal,
            target,
            &before_events,
            &before_state,
            &before_pending,
        )?;
        let (new_journal, new_runtime) = reopen_unchanged(
            runtime,
            journal,
            dir.path(),
            &before_rows,
            &[target, control],
        )?;
        (journal, runtime) = (new_journal, new_runtime);
    }
    try_assert_eq!(
        wire(
            &mut server,
            &mut runtime,
            &path,
            IpcCommand::CancelRun,
            71111,
            &[0xff]
        )?,
        IpcResponse::BadRequest
    )?;
    unchanged_after(
        &runtime,
        &journal,
        target,
        &before_events,
        &before_state,
        &before_pending,
    )?;
    let (new_journal, new_runtime) = reopen_unchanged(
        runtime,
        journal,
        dir.path(),
        &before_rows,
        &[target, control],
    )?;
    (journal, runtime) = (new_journal, new_runtime);
    try_assert_eq!(
        request(
            &mut server,
            &mut runtime,
            &path,
            IpcCommand::CancelRun,
            71072,
            IpcPayload::CancelRun { run_id: target }
        )?,
        IpcResponse::AcceptedRun {
            run_id: target.get()
        }
    )?;
    for _ in 0..8 {
        runtime.tick_all()?;
    }
    let cancelled = events(&journal, target)?;
    try_assert_eq!(cancelled.iter().filter(|event| matches!(event, JournalEvent::RunCancelled { run, attempt: 1, .. } if *run == target)).count(), 1)?;
    try_assert_eq!(cancelled.iter().filter(|event| matches!(event, JournalEvent::ActionAbandoned { ticket: abandoned, .. } if *abandoned == ticket)).count(), 1)?;
    try_assert_eq!(
        cancelled
            .iter()
            .filter(|event| matches!(event, JournalEvent::ActionCompletedEnvelope { .. }))
            .count(),
        0
    )?;
    try_assert_eq!(
        cancelled
            .iter()
            .filter(|event| matches!(event, JournalEvent::ActionFailedEvent { .. }))
            .count(),
        0
    )?;
    try_assert_eq!(
        cancelled
            .iter()
            .filter(|event| matches!(event, JournalEvent::RunFinished { .. }))
            .count(),
        0
    )?;
    try_assert_eq!(
        cancelled
            .iter()
            .filter(|event| matches!(event, JournalEvent::RetryTimerScheduled { .. }))
            .count(),
        0
    )?;
    let abandoned_at = cancelled.iter().position(|event| matches!(event, JournalEvent::ActionAbandoned { ticket: abandoned, .. } if *abandoned == ticket)).ok_or("missing abandoned ticket")?;
    let cancelled_at = cancelled.iter().position(|event| matches!(event, JournalEvent::RunCancelled { run, attempt: 1, reason: None, .. } if *run == target)).ok_or("missing terminal cancellation")?;
    ensure!(abandoned_at < cancelled_at)?;
    try_assert_eq!(runtime.lookup_pending_action_ticket(target, 1), None)?;
    try_assert_eq!(
        runtime.lookup_pending_action_ticket(control, 1),
        Some(control_ticket)
    )?;
    try_assert_eq!(events(&journal, control)?, control_events)?;
    try_assert_eq!(runtime.inspect_run_state(control)?, &control_state)?;
    try_assert_eq!(runtime.counters_snapshot().runs_failed, 1)?;
    let trace = runtime.drain_trace();
    try_assert_eq!(trace.iter().filter(|event| matches!(event, vb_runtime::trace::TraceEvent::RunCancelled { run } if *run == target)).count(), 1)?;
    try_assert_eq!(trace.iter().filter(|event| matches!(event, vb_runtime::trace::TraceEvent::RunCancelled { run } if *run == control)).count(), 0)?;
    try_assert_eq!(
        request(
            &mut server,
            &mut runtime,
            &path,
            IpcCommand::CancelRun,
            71073,
            IpcPayload::CancelRun { run_id: target }
        )?,
        IpcResponse::AcceptedRun {
            run_id: target.get()
        }
    )?;
    for _ in 0..3 {
        runtime.tick_all()?;
    }
    try_assert_eq!(events(&journal, target)?, cancelled)?;
    try_assert_eq!(
        runtime.lookup_pending_action_ticket(control, 1),
        Some(control_ticket)
    )?;
    drop(runtime);
    drop(journal);
    drop(server);
    ensure!(
        !path.try_exists()?,
        "dropping the server removes its socket"
    )?;
    let terminal_rows = raw_rows(dir.path())?;
    try_assert_ne!(terminal_rows, before_rows)?;
    let (mut server, reopened_path) = socket(dir.path())?;
    try_assert_eq!(path, reopened_path)?;
    let (journal, mut recovered) = open(dir.path())?;
    let refusal = recovered.recover_and_resume(target);
    ensure!(
        matches!(
            refusal,
            Err(vb_runtime::RuntimeError::RecoveryCannotResume { .. })
        ),
        "{refusal:?}"
    )?;
    try_assert_eq!(events(&journal, target)?, cancelled)?;
    try_assert_eq!(
        request(
            &mut server,
            &mut recovered,
            &path,
            IpcCommand::InspectRun,
            71074,
            IpcPayload::InspectRun { run_id: target }
        )?,
        IpcResponse::RuntimeError {
            message: String::from("run not found")
        }
    )?;
    try_assert_eq!(
        request(
            &mut server,
            &mut recovered,
            &path,
            IpcCommand::FailAction,
            71075,
            IpcPayload::FailActionTicket {
                ticket,
                error: b"duplicate".to_vec()
            }
        )?,
        IpcResponse::BadRequest
    )?;
    try_assert_eq!(events(&journal, target)?, cancelled)?;
    drop(server);
    drop(recovered);
    drop(journal);
    try_assert_eq!(raw_rows(dir.path())?, terminal_rows)?;
    Ok(())
}
