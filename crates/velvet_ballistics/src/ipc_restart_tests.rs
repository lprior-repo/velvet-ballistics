use super::{
    IpcJournalService, STARTUP_HEADER_SCAN_LIMIT, StorageWorkflowResolver, recover_startup,
};
use std::io::{Read, Write};
use std::num::NonZeroUsize;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::time::Duration;
use vb_core::{CompiledNodeKind, RunId, SlotIdx, SlotValue, StepIdx};
use vb_ipc::server::{IpcResponse, IpcServer};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[path = "ipc_restart_tests/admission_retry.rs"]
mod admission_retry;

#[path = "ipc_restart_tests/ask_boundary.rs"]
mod ask_boundary;

#[path = "ipc_restart_tests/authority_model.rs"]
mod authority_model;

struct RestartSession {
    service: IpcJournalService,
    runtime: vb_runtime::runtime::Runtime,
    resolver: StorageWorkflowResolver,
    server: IpcServer,
    client: UnixStream,
}

impl RestartSession {
    fn open(db: &std::path::Path, socket: &std::path::Path) -> TestResult<Self> {
        Self::open_with(
            db,
            socket,
            Default::default(),
            vb_storage::StorageLimits::DEFAULT,
        )
    }

    fn open_with(
        db: &std::path::Path,
        socket: &std::path::Path,
        config: vb_runtime::shard::ShardConfig,
        limits: vb_storage::StorageLimits,
    ) -> TestResult<Self> {
        let journal = Arc::new(vb_storage::FjallJournal::open(db, None)?);
        let queue = Arc::new(vb_storage::JournalWriterQueue::new(1024, 64, limits)?);
        let sink = vb_runtime::journal::RuntimeJournalConfig::new(
            vb_storage::DurabilityProfile::Journaled,
        )
        .shared_journal(Arc::clone(&journal), Arc::clone(&queue))?;
        let runtime = vb_runtime::runtime::Runtime::new(NonZeroUsize::MIN, config, sink)
            .map_err(|error| format!("valid test configuration: {error:?}"))?;
        let server = IpcServer::bind(socket)?;
        let client = Self::connect(socket)?;
        Ok(Self {
            resolver: StorageWorkflowResolver {
                journal: Arc::clone(&journal),
                available_names: Default::default(),
            },
            service: IpcJournalService { journal, queue },
            runtime,
            server,
            client,
        })
    }

    fn connect(socket: &std::path::Path) -> TestResult<UnixStream> {
        let client = UnixStream::connect(socket)?;
        client.set_write_timeout(Some(Duration::from_secs(1)))?;
        Ok(client)
    }

    fn turn(&mut self) -> TestResult<bool> {
        Ok(self.service.turn(
            &mut self.server,
            &mut self.runtime,
            &mut self.resolver,
            Some(Duration::from_millis(5)),
        )?)
    }

    fn write_request(
        &mut self,
        command: vb_ipc::IpcCommand,
        correlation: u64,
        declared_len: usize,
        bytes: &[u8],
    ) -> TestResult {
        self.client.set_nonblocking(false)?;
        let header =
            vb_ipc::IpcFrameHeader::new(command, 0, correlation, u32::try_from(declared_len)?);
        self.client.write_all(&header.encode()?)?;
        self.client.write_all(bytes)?;
        Ok(())
    }

    fn request(
        &mut self,
        command: vb_ipc::IpcCommand,
        correlation: u64,
        payload: &[u8],
    ) -> TestResult<(IpcResponse, bool)> {
        self.request_with_turn(command, correlation, payload, Self::turn)
    }

    fn request_with_turn<T: serde::de::DeserializeOwned>(
        &mut self,
        command: vb_ipc::IpcCommand,
        correlation: u64,
        payload: &[u8],
        mut turn: impl FnMut(&mut Self) -> TestResult<bool>,
    ) -> TestResult<(T, bool)> {
        self.write_request(command, correlation, payload.len(), payload)?;
        self.client.set_nonblocking(true)?;
        let mut received = Vec::new();
        for _ in 0..32 {
            let alive = turn(self)?;
            let mut chunk = [0u8; 512];
            match self.client.read(&mut chunk) {
                Ok(0) => return Err("IPC closed before a complete response".into()),
                Ok(count) => {
                    let bytes = chunk.get(..count).ok_or("invalid response read count")?;
                    received.extend_from_slice(bytes);
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(error.into()),
            }
            if received.len() > 4096 {
                return Err("unexpectedly large IPC response".into());
            }
            if received.len() >= vb_ipc::IPC_HEADER_LEN {
                let header_bytes = received
                    .get(..vb_ipc::IPC_HEADER_LEN)
                    .ok_or("response header missing")?;
                let header_bytes = <[u8; vb_ipc::IPC_HEADER_LEN]>::try_from(header_bytes)?;
                check_assert_eq!(header_bytes.get(4..6), Some(1u16.to_le_bytes().as_slice()));
                let response = vb_ipc::IpcFrameHeader::decode(
                    &header_bytes,
                    vb_ipc::MaxPayloadBytes::DEFAULT,
                )?;
                check_assert_eq!(response.correlation, correlation);
                check_assert_eq!(response.command, command);
                let end = vb_ipc::IPC_HEADER_LEN
                    .checked_add(usize::try_from(response.payload_len)?)
                    .ok_or("response length overflow")?;
                if end > 4096 {
                    return Err("unexpectedly large response payload".into());
                }
                if received.len() >= end {
                    check_assert_eq!(received.len(), end);
                    let payload = received
                        .get(vb_ipc::IPC_HEADER_LEN..end)
                        .ok_or("response payload missing")?;
                    let (decoded, trailing) = postcard::take_from_bytes(payload)?;
                    check_condition!(trailing.is_empty());
                    return Ok((decoded, alive));
                }
            }
        }
        Err("IPC response did not arrive within bounded service turns".into())
    }

    fn shutdown(&mut self, correlation: u64) -> TestResult {
        let (response, alive) = self.request(vb_ipc::IpcCommand::Shutdown, correlation, &[])?;
        check_assert_eq!(response, IpcResponse::ShuttingDown);
        check_condition!(!alive);
        let pending = self.service.queue.pending_profile_counts()?;
        check_assert_eq!(pending.journaled, 0);
        check_assert_eq!(pending.strict, 0);
        Ok(())
    }
}

fn scalar_ask_workflow() -> TestResult<vb_core::CompiledWorkflow> {
    scalar_ask_with_slots(2, Box::new([]))
}

fn scalar_ask_with_slots(
    slot_count: u16,
    input_slots: Box<[vb_core::CompiledInputSlot]>,
) -> TestResult<vb_core::CompiledWorkflow> {
    let mut parts = vb_core::WorkflowParts {
        name: "ipc-restart-scalar-ask".into(),
        digest: vb_core::WorkflowDigest::from_bytes([0; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: Box::from([
            vb_core::workflow::node(
                StepIdx::new(0),
                CompiledNodeKind::SetConst {
                    value: vb_core::ConstIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(1)),
            ),
            vb_core::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::Ask {
                    prompt: SlotIdx::new(0),
                    timeout_slot: None.into(),
                },
                Some(SlotIdx::new(1)),
                Some(StepIdx::new(2)),
            ),
            vb_core::workflow::node(
                StepIdx::new(2),
                CompiledNodeKind::AskResume {
                    answer: SlotIdx::new(1),
                },
                Some(SlotIdx::new(1)),
                Some(StepIdx::new(3)),
            ),
            vb_core::workflow::node(
                StepIdx::new(3),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(1),
                },
                None,
                None,
            ),
        ]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::from([vb_core::ConstValue::I64(7)]),
        slot_count,
        symbols_count: 0,
        entry: StepIdx::new(0),
        step_names: Box::new([]),
        resource_contract: vb_core::ResourceContract::DEFAULT,
        input_slots,
    };
    parts.digest = vb_core::WorkflowDigest::from_bytes(
        *blake3::hash(&postcard::to_allocvec(&parts)?).as_bytes(),
    );
    Ok(vb_core::CompiledWorkflow::try_from_parts(parts)?)
}

fn assert_open_ask_history(events: &[vb_storage::JournalEvent]) {
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, vb_storage::JournalEvent::AskScheduledEvent { .. }))
            .count(),
        1
    );
    assert!(!events.iter().any(|event| matches!(
        event,
        vb_storage::JournalEvent::AskAnsweredEvent { .. }
            | vb_storage::JournalEvent::AskTimedOutEvent { .. }
            | vb_storage::JournalEvent::RunFinished { .. }
            | vb_storage::JournalEvent::RunFailedEvent { .. }
            | vb_storage::JournalEvent::RunCancelled { .. }
            | vb_storage::JournalEvent::RunKilled { .. }
    )));
}

fn ask_submission_payload(
    command: vb_ipc::IpcCommand,
    run: RunId,
    workflow: &vb_core::CompiledWorkflow,
    input: Vec<u8>,
) -> TestResult<Vec<u8>> {
    let submit = vb_ipc::SubmitRunPayload {
        run_id: run,
        workflow: workflow.digest(),
        input,
    };
    let payload = match command {
        vb_ipc::IpcCommand::SubmitRun => vb_ipc::IpcPayload::SubmitRun(submit),
        vb_ipc::IpcCommand::SubmitRunInline => vb_ipc::IpcPayload::SubmitRunInline(submit),
        _ => return Err("expected a submission command".into()),
    };
    Ok(postcard::to_allocvec(&payload)?)
}

#[test]
fn socket_acknowledges_admission_with_a_committed_prefix_before_any_shard_tick() -> TestResult {
    use vb_ipc::IpcCommand;
    use vb_storage::JournalEvent as Event;

    let dir = tempfile::Builder::new().prefix("s").tempdir()?;
    let db = dir.path().join("journal");
    let mut session = RestartSession::open(&db, &dir.path().join("ipc.sock"))?;
    let workflow = scalar_ask_workflow()?;
    vb_storage::submit_artifact(
        &session.service.journal,
        &workflow,
        vb_core::RuntimePolicy::Strict,
    )?;
    let run = RunId::new(80);
    let command = IpcCommand::SubmitRun;
    let payload = ask_submission_payload(command, run, &workflow, Vec::new())?;
    let (response, _) =
        session.request_with_turn::<IpcResponse>(command, 10, &payload, |session| {
            Ok(session.server.poll_once_with_resolver(
                &mut session.runtime,
                Some(Duration::from_millis(5)),
                Some(&mut session.resolver),
            )?)
        })?;
    check_assert_eq!(response, IpcResponse::AcceptedRun { run_id: run.get() });
    let events = session.service.journal.events_for_run_full(run)?;
    check_condition!(
        matches!(events.as_slice(), [
        Event::RunAccepted { run: admitted, seq: vb_storage::EventSeq::ZERO, workflow: digest },
            Event::RunAdmissionBudget { .. },
            Event::CompatibilityDecisionEvent { .. },
            Event::RunBudgetOriginEvent { .. },
    ] if *admitted == run && *digest == workflow.digest()),
        "unexpected admission prefix: {events:?}"
    );
    check_condition!(session.service.journal.run_inputs(run)?.is_some());
    check_assert_eq!(session.service.queue.pending_profile_counts()?.journaled, 0);
    drop(session);

    let mut reopened = RestartSession::open(&db, &dir.path().join("reopen.sock"))?;
    check_assert_eq!(reopened.service.journal.events_for_run_full(run)?, events);
    recover_startup(
        &reopened.service,
        &mut reopened.runtime,
        STARTUP_HEADER_SCAN_LIMIT,
    )?;
    let recovered = reopened.service.journal.events_for_run_full(run)?;
    check_condition!(recovered.starts_with(&events));
    assert_open_ask_history(&recovered);
    Ok(())
}

#[test]
fn socket_submit_refuses_duplicate_and_capacity_without_stopping_service() -> TestResult {
    use vb_ipc::IpcCommand;
    use vb_runtime::RuntimeError;
    for command in [IpcCommand::SubmitRun, IpcCommand::SubmitRunInline] {
        let dir = tempfile::Builder::new().prefix("s").tempdir()?;
        let config = vb_runtime::shard::ShardConfig {
            max_active_runs: 1,
            ..Default::default()
        };
        let mut session = RestartSession::open_with(
            &dir.path().join("journal"),
            &dir.path().join("ipc.sock"),
            config,
            vb_storage::StorageLimits::DEFAULT,
        )?;
        let workflow = scalar_ask_workflow()?;
        vb_storage::submit_artifact(
            &session.service.journal,
            &workflow,
            vb_core::RuntimePolicy::Strict,
        )?;
        let first = RunId::new(81);
        let other = RunId::new(82);
        let payload = ask_submission_payload(command, first, &workflow, Vec::new())?;
        check_assert_eq!(
            session.request(command, 11, &payload)?,
            (
                IpcResponse::AcceptedRun {
                    run_id: first.get()
                },
                true
            )
        );
        let original = session.service.journal.events_for_run_full(first)?;
        assert_open_ask_history(&original);
        check_condition!(session.service.journal.run_inputs(first)?.is_some());
        let expected = [
            (first, RuntimeError::RunAlreadyExists),
            (
                other,
                RuntimeError::ActiveRunCapacityExceeded { capacity: 1 },
            ),
        ];
        for (run, error) in expected {
            let payload = ask_submission_payload(command, run, &workflow, Vec::new())?;
            check_assert_eq!(
                session.request(command, 12, &payload)?,
                (
                    IpcResponse::RuntimeError {
                        message: format!("0x{:04X}: {error}", error.diagnostic_code().code()),
                    },
                    true
                )
            );
            check_assert_eq!(
                session.request(IpcCommand::Health, 13, &[])?,
                (IpcResponse::Healthy, true)
            );
            check_assert_eq!(
                session.service.journal.events_for_run_full(first)?,
                original
            );
            check_condition!(
                session
                    .service
                    .journal
                    .events_for_run_full(other)?
                    .is_empty()
            );
            check_condition!(session.service.journal.run_inputs(other)?.is_none());
        }
        session.shutdown(14)?;
    }
    Ok(())
}

#[test]
fn socket_submit_admission_storage_failure_is_fatal_and_unacknowledged() -> TestResult {
    use vb_ipc::{IpcCommand, server::IpcServerError};
    use vb_runtime::RuntimeError;
    let dir = tempfile::Builder::new().prefix("s").tempdir()?;
    let limits = vb_storage::StorageLimits {
        max_journal_event_payload_bytes: 1,
    };
    let mut session = RestartSession::open_with(
        &dir.path().join("journal"),
        &dir.path().join("ipc.sock"),
        Default::default(),
        limits,
    )?;
    let workflow = scalar_ask_workflow()?;
    vb_storage::submit_artifact(
        &session.service.journal,
        &workflow,
        vb_core::RuntimePolicy::Strict,
    )?;
    let run = RunId::new(83);
    let payload = ask_submission_payload(IpcCommand::SubmitRun, run, &workflow, Vec::new())?;
    let Err(error) = session.request(IpcCommand::SubmitRun, 15, &payload) else {
        return Err("refused storage append must not produce a response".into());
    };
    check_condition!(
        matches!(
            error.downcast_ref::<super::IpcServiceError>(),
            Some(super::IpcServiceError::Ipc(IpcServerError::SubmissionFailed {
                source: RuntimeError::AdmissionHeaderPersistenceFailed { source },
            })) if matches!(&**source, vb_storage::JournalError::PayloadTooLarge { .. })
        ),
        "unexpected storage failure: {error:?}"
    );
    check_condition!(session.service.journal.events_for_run_full(run)?.is_empty());
    check_condition!(session.service.journal.run_inputs(run)?.is_none());
    check_assert_eq!(session.runtime.counters_snapshot().runs_submitted, 0);
    check_condition!(
        matches!(session.client.read(&mut [0; 1]), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
    );
    Ok(())
}

#[test]
fn socket_submitted_scalar_ask_survives_graceful_close_and_fjall_reopen() -> TestResult {
    let dir = tempfile::Builder::new().prefix("s").tempdir()?;
    if dir
        .path()
        .join("second.sock")
        .as_os_str()
        .as_encoded_bytes()
        .len()
        >= 108
    {
        return Err("configured scratch path exceeds Unix socket limit".into());
    }
    let db = dir.path().join("journal");
    let first_socket = dir.path().join("first.sock");
    let second_socket = dir.path().join("second.sock");
    let run = RunId::new(86_068);
    let ask_step = StepIdx::new(1);
    let (original_ticket, original_history) = {
        let mut session = RestartSession::open(&db, &first_socket)?;
        let workflow = scalar_ask_workflow()?;
        vb_storage::submit_artifact(
            &session.service.journal,
            &workflow,
            vb_core::RuntimePolicy::Strict,
        )?;
        check_condition!(session.service.journal.events_for_run(run)?.is_empty());
        let payload =
            postcard::to_allocvec(&vb_ipc::IpcPayload::SubmitRun(vb_ipc::SubmitRunPayload {
                run_id: run,
                workflow: workflow.digest(),
                input: Vec::new(),
            }))?;
        let (response, alive) = session.request(vb_ipc::IpcCommand::SubmitRun, 101, &payload)?;
        check_assert_eq!(response, IpcResponse::AcceptedRun { run_id: run.get() });
        check_condition!(alive);
        let ticket = session
            .runtime
            .lookup_pending_ask_ticket(run, ask_step)
            .ok_or("socket submission did not install the untimed Ask")?;
        let history = session.service.journal.events_for_run(run)?;
        assert_open_ask_history(&history);
        session.shutdown(102)?;
        check_assert_eq!(
            session.runtime.lookup_pending_ask_ticket(run, ask_step),
            Some(ticket)
        );
        check_assert_eq!(session.service.journal.events_for_run(run)?, history);
        check_condition!(session.service.journal.run_header(run)?.is_none());
        (ticket, history)
    };
    let mut session = RestartSession::open(&db, &second_socket)?;
    check_condition!(session.service.journal.run_header(run)?.is_none());
    check_assert_eq!(
        session.service.journal.events_for_run(run)?,
        original_history
    );
    check_assert_eq!(
        session.runtime.lookup_pending_ask_ticket(run, ask_step),
        None
    );
    recover_startup(
        &session.service,
        &mut session.runtime,
        STARTUP_HEADER_SCAN_LIMIT,
    )?;
    check_assert_eq!(
        session.runtime.lookup_pending_ask_ticket(run, ask_step),
        Some(original_ticket)
    );
    check_assert_eq!(
        session.service.journal.events_for_run(run)?,
        original_history
    );
    let pending = session.service.queue.pending_profile_counts()?;
    check_assert_eq!(pending.journaled, 0);
    check_assert_eq!(pending.strict, 0);
    let payload = postcard::to_allocvec(&vb_ipc::IpcPayload::AnswerAskBound {
        run_id: run,
        ticket: u64::from(ask_step.get()),
        boundary_seq: original_ticket.boundary_seq().get(),
        answer: postcard::to_allocvec(&SlotValue::I64(77))?,
        taint: Some(vb_core::Taint::Clean),
    })?;
    let (response, alive) = session.request(vb_ipc::IpcCommand::AnswerAsk, 103, &payload)?;
    check_assert_eq!(response, IpcResponse::AcceptedRun { run_id: run.get() });
    check_condition!(alive);
    check_assert_eq!(
        session.runtime.lookup_pending_ask_ticket(run, ask_step),
        None
    );
    check_assert_eq!(session.runtime.counters_snapshot().runs_completed, 1);
    let completed = session.service.journal.events_for_run(run)?;
    check_condition!(completed.starts_with(&original_history));
    check_assert_eq!(
        completed
            .iter()
            .filter(|event| matches!(event, vb_storage::JournalEvent::AskScheduledEvent { .. }))
            .count(),
        1
    );
    check_assert_eq!(
        completed
            .iter()
            .filter(|event| matches!(event, vb_storage::JournalEvent::AskAnsweredEvent { .. }))
            .count(),
        1
    );
    check_assert_eq!(
        completed
            .iter()
            .filter(|event| matches!(event, vb_storage::JournalEvent::RunFinished { .. }))
            .count(),
        1
    );
    let expected_answer = postcard::to_allocvec(&SlotValue::I64(77))?;
    check_condition!(completed.iter().any(|event| matches!(event,
        vb_storage::JournalEvent::SlotWrittenEvent { slot, value, .. }
        if *slot == original_ticket.answer_slot()
            && value.as_deref() == Some(expected_answer.as_slice())
    )));
    let (finish_index, result_slot) = completed
        .iter()
        .enumerate()
        .find_map(|(index, event)| match event {
            vb_storage::JournalEvent::RunFinished { result, .. } => Some((index, *result)),
            _ => None,
        })
        .ok_or("run completion missing")?;
    check_assert_eq!(result_slot, SlotIdx::new(1));
    let final_result_write = completed
        .get(..finish_index)
        .ok_or("completion position missing")?
        .iter()
        .rev()
        .find_map(|event| match event {
            vb_storage::JournalEvent::SlotWrittenEvent { slot, value, .. }
                if *slot == result_slot =>
            {
                Some(value)
            }
            _ => None,
        })
        .ok_or("result slot was not written before completion")?;
    let final_result = final_result_write
        .as_deref()
        .ok_or("final result slot write did not capture a value")?;
    check_assert_eq!(final_result, expected_answer.as_slice());
    check_assert_eq!(
        postcard::from_bytes::<SlotValue>(final_result)?,
        SlotValue::I64(77)
    );
    session.shutdown(104)?;
    check_assert_eq!(session.service.journal.events_for_run(run)?, completed);
    Ok(())
}

#[path = "ipc_restart_tests/shutdown_drain.rs"]
mod shutdown_drain;
