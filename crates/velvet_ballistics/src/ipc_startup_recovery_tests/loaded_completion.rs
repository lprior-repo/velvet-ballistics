use super::*;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;
use vb_storage::{EventSeq, JournalEvent};

fn queued(run: u64, seq: u64, digest: u8) -> JournalEvent {
    JournalEvent::RunAccepted {
        run: RunId::new(run),
        seq: EventSeq::new(seq),
        workflow: WorkflowDigest::from_bytes([digest; 32]),
    }
}

fn request(path: &std::path::Path, ticket: vb_core::ActionTicket) -> TestResult<UnixStream> {
    let mut peer = UnixStream::connect(path)?;
    let output = postcard::to_allocvec(&vb_ipc::IpcActionOutputPayload {
        output_slot: SlotIdx::new(1),
        value: SlotValue::I64(23),
        taint: vb_core::Taint::Clean,
    })?;
    let payload =
        postcard::to_allocvec(&vb_ipc::IpcPayload::CompleteActionTicket { ticket, output })?;
    peer.write_all(&vb_ipc::encode_frame(
        vb_ipc::IpcCommand::CompleteAction,
        0,
        226,
        &payload,
    )?)?;
    peer.set_nonblocking(true)?;
    Ok(peer)
}

fn pending(
    service: &IpcJournalService,
) -> TestResult<(vb_runtime::runtime::Runtime, vb_core::ActionTicket)> {
    let run = RunId::new(900);
    let policy = RuntimePolicy::Journaled;
    let ticket = seed_startup_run_with_policy(service, run, true, policy)?.ok_or("no ticket")?;
    let mut runtime = startup_runtime_with_policy(service, policy)?;
    recover_startup(service, &mut runtime, STARTUP_HEADER_SCAN_LIMIT)?;
    check_assert_eq!(runtime.lookup_pending_action_ticket(run, 0), Some(ticket));
    Ok((runtime, ticket))
}

// Single-row entries force a 64-row first flush, not an oversized atomic group.
fn fill(service: &IpcJournalService, fault: Option<u64>) -> TestResult {
    if fault.is_some() {
        service.journal.append_journaled(&queued(902, 0, 9))?;
    }
    for seq in 0..u64::from(SERVER_QUEUE_ROWS) {
        service.queue.enqueue_journaled(if Some(seq) == fault {
            queued(902, 0, 8)
        } else {
            queued(901, seq, 7)
        })?;
    }
    check_assert_eq!(
        service.queue.pending_profile_counts()?.journaled,
        usize::from(SERVER_QUEUE_ROWS)
    );
    Ok(())
}

struct Loaded {
    service: IpcJournalService,
    runtime: vb_runtime::runtime::Runtime,
    ticket: vb_core::ActionTicket,
    server: vb_ipc::server::IpcServer,
    peer: UnixStream,
}

impl Loaded {
    fn new(dir: &tempfile::TempDir, fault: Option<u64>) -> TestResult<Self> {
        let service = startup_service(dir.path())?;
        let (runtime, ticket) = pending(&service)?;
        let path = dir.path().join("s");
        let server = vb_ipc::server::IpcServer::bind(&path)?;
        fill(&service, fault)?;
        let peer = request(&path, ticket)?;
        Ok(Self {
            service,
            runtime,
            ticket,
            server,
            peer,
        })
    }

    fn turn(&mut self) -> Result<bool, IpcServiceError> {
        let mut resolver = StorageWorkflowResolver {
            journal: Arc::clone(&self.service.journal),
            available_names: Default::default(),
        };
        self.service.turn(
            &mut self.server,
            &mut self.runtime,
            &mut resolver,
            Some(Duration::ZERO),
        )
    }

    fn no_reply(&mut self) -> TestResult {
        let read = self.peer.read(&mut [0; 1]);
        check_condition!(matches!(read, Err(e) if e.kind() == std::io::ErrorKind::WouldBlock));
        Ok(())
    }

    fn check_prefix(&self, len: u64) -> TestResult {
        let rows = self.service.journal.events_for_run(RunId::new(901))?;
        check_assert_eq!(
            rows,
            (0..len).map(|seq| queued(901, seq, 7)).collect::<Vec<_>>()
        );
        Ok(())
    }
}

#[test]
fn completion_waits_for_full_writer_backlog() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut load = Loaded::new(&dir, None)?;
    check_condition!(load.turn()?);
    check_assert_eq!(load.service.queue.pending_profile_counts()?.journaled, 0);
    check_condition!(load.server.has_pending_responses());
    load.no_reply()?;
    load.check_prefix(u64::from(SERVER_QUEUE_ROWS))?;
    let rows = load.service.journal.events_for_run(load.ticket.run)?;
    check_condition!(rows.iter().any(|row| matches!(row, JournalEvent::ActionCompletedEnvelope { ticket, .. } if *ticket == load.ticket)));
    check_condition!(load.turn()?);
    let header = vb_ipc::read_frame_header(&mut load.peer)?;
    check_assert_eq!(header.correlation, 226);
    let bytes = vb_ipc::read_frame_payload(&mut load.peer, &header)?;
    check_assert_eq!(
        postcard::from_bytes::<vb_ipc::server::IpcResponse>(&bytes)?,
        vb_ipc::server::IpcResponse::AcceptedRun {
            run_id: load.ticket.run.get()
        }
    );
    Ok(())
}

#[test]
fn failed_backlog_flush_cannot_acknowledge_completion() -> TestResult {
    for fault in [0, 64, 960] {
        let dir = tempfile::tempdir()?;
        let mut load = Loaded::new(&dir, Some(fault))?;
        let result = load.turn();
        check_condition!(
            matches!(result, Err(IpcServiceError::Storage(vb_storage::JournalError::DuplicateEvent {run,seq})) if run == RunId::new(902) && seq == EventSeq::new(0))
        );
        load.no_reply()?;
        load.check_prefix(fault)?;
        check_assert_eq!(
            load.service.journal.events_for_run(RunId::new(902))?,
            vec![queued(902, 0, 9)]
        );
        check_assert_eq!(load.server.has_pending_responses(), fault != 0);
    }
    Ok(())
}
