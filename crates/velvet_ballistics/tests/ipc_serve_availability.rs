//! `ipc-serve` must refuse one bad request or one bad row, never stop serving.
#![forbid(unsafe_code)]

#[cfg(test)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use vb_ipc::client::IpcClient;
use vb_ipc::server::IpcResponse as Reply;
use vb_ipc::{IpcCommand, IpcPayload, MaxPayloadBytes};
use vb_storage::{FjallJournal, JournalEvent};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const START_LIMIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(20);

struct Server {
    child: Child,
    socket: PathBuf,
}

impl Server {
    fn start(dir: &Path, name: &str) -> TestResult<Self> {
        Self::start_limited(dir, name, None)
    }

    fn start_limited(dir: &Path, name: &str, descriptors: Option<u32>) -> TestResult<Self> {
        let socket = dir.join(name);
        let limit = descriptors.map_or_else(String::new, |count| format!("ulimit -n {count}; "));
        let child = Command::new("sh")
            .arg("-c")
            .arg(format!("{limit}exec \"$0\" \"$@\""))
            .arg(env!("CARGO_BIN_EXE_velvet-ballistics"))
            .args(["ipc-serve", "--socket"])
            .arg(&socket)
            .arg("--db")
            .arg(dir.join("db"))
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut server = Self { child, socket };
        let started = Instant::now();
        while started.elapsed() < START_LIMIT {
            server.require_running("startup")?;
            if server.health().is_ok() {
                return Ok(server);
            }
            std::thread::sleep(POLL);
        }
        Err("server did not become healthy".into())
    }

    fn client(&self) -> TestResult<IpcClient> {
        let client = IpcClient::connect(&self.socket)?;
        client.set_read_timeout(Some(Duration::from_secs(5)))?;
        Ok(client)
    }

    fn health(&self) -> TestResult {
        let mut client = self.client()?;
        client.health(1)?;
        client.recv_response(MaxPayloadBytes::DEFAULT)?;
        Ok(())
    }

    fn require_running(&mut self, stage: &str) -> TestResult {
        let Some(status) = self.child.try_wait()? else {
            return Ok(());
        };
        let mut message = String::new();
        if let Some(mut stderr) = self.child.stderr.take() {
            std::io::Read::read_to_string(&mut stderr, &mut message)?;
        }
        Err(format!(
            "server stopped during {stage}: {status}: {}",
            message.trim()
        )
        .into())
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if self.child.kill().is_ok() {
            drop(self.child.wait());
        }
    }
}

fn vb(args: &[&str], paths: &[(&str, &Path)]) -> TestResult {
    let mut command = Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"));
    command.args(args);
    for (flag, path) in paths {
        command.arg(flag).arg(path);
    }
    let output = command.output()?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!("{args:?}: {}", String::from_utf8_lossy(&output.stderr)).into())
}

fn submit(dir: &Path, workflow: &str, durability: &str) -> TestResult {
    let source = dir.join("workflow.yaml");
    let input = dir.join("input.bin");
    std::fs::write(&source, workflow)?;
    std::fs::write(&input, [])?;
    let source = source.to_str().ok_or("workflow path")?;
    vb(
        &["submit", source, "--durability", durability],
        &[("--input-bin", &input), ("--db", &dir.join("db"))],
    )
}

fn chain(steps: usize) -> String {
    let mut text =
        String::from("version: velvet-ballistics/v1\nname: chain\nwhen:\n  manual: {}\nsteps:\n");
    for step in 0..steps {
        text.push_str(&format!(
            "  - id: s{step}\n    set:\n      output: v{step}\n      value: \"1\"\n"
        ));
    }
    text.push_str("  - id: done\n    finish:\n      result: v0\n");
    text
}

#[test]
fn cancelling_an_unknown_run_leaves_the_server_running() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut server = Server::start(dir.path(), "s")?;
    let mut client = server.client()?;
    let payload = IpcPayload::CancelRun {
        run_id: vb_core::RunId::new(987_654),
    };
    client.send_command(IpcCommand::CancelRun, 2, &payload)?;
    let (_, response) = client.recv_response(MaxPayloadBytes::DEFAULT)?;
    std::thread::sleep(Duration::from_millis(500));
    server.require_running(&format!("cancel (reply {response:?})"))?;
    server.health()
}

#[test]
fn doctor_leaves_a_healthy_database_servable() -> TestResult {
    let dir = tempfile::tempdir()?;
    drop(Server::start(dir.path(), "a")?);
    vb(&["doctor"], &[("--db", &dir.path().join("db"))])?;
    drop(Server::start(dir.path(), "b")?);
    Ok(())
}

#[test]
fn a_submission_without_durability_leaves_the_database_servable() -> TestResult {
    let dir = tempfile::tempdir()?;
    store_without_durability(&dir.path().join("db"), &chain(1))?;
    drop(Server::start(dir.path(), "a")?);
    Ok(())
}

/// `submit --durability none` is refused now. Databases written before that still hold such rows.
fn store_without_durability(db: &Path, text: &str) -> TestResult {
    let run = vb_core::RunId::new(1);
    let workflow = vb_compile::compile_workflow(text.as_bytes()).map_err(|e| format!("{e:?}"))?;
    let source = vb_storage::WorkflowSourceRecord {
        digest: vb_core::WorkflowDigest::from_bytes(blake3::hash(text.as_bytes()).into()),
        source: text.as_bytes().to_vec(),
    };
    let policy = vb_core::RuntimePolicy::Relaxed;
    let artifact = vb_storage::admission::prepare_compiled_artifact(&workflow, policy, &[])?;
    let inputs = vb_storage::RunInputsRecord::new(
        run,
        artifact.digest,
        source.digest,
        &workflow,
        Box::default(),
    )?;
    let header = vb_storage::RunHeaderRecord {
        run,
        workflow_id: vb_core::WorkflowId::new(0),
        compiled_digest: workflow.digest(),
        status: 0,
        accepted_at_ms: 1,
    };
    let journal = vb_storage::FjallJournal::open(db, None)?;
    let submission = vb_storage::RunSubmission::new(source, artifact, inputs, header)?;
    journal.commit_run_submission(&submission, policy)?;
    Ok(())
}

#[test]
fn a_long_run_without_suspension_finishes_and_leaves_the_server_running() -> TestResult {
    let dir = tempfile::tempdir()?;
    submit(dir.path(), &chain(400), "strict")?;
    require_finished(dir.path(), 8, "a 400-step run")
}

#[test]
fn several_long_runs_resumed_at_startup_leave_the_server_running() -> TestResult {
    let dir = tempfile::tempdir()?;
    for _ in 0..3 {
        submit(dir.path(), &chain(400), "strict")?;
    }
    let mut server = Server::start(dir.path(), "a")?;
    std::thread::sleep(Duration::from_secs(2));
    server.require_running("three 400-step runs resumed at startup")
}

#[test]
fn a_short_strict_run_finishes_and_leaves_the_server_running() -> TestResult {
    let dir = tempfile::tempdir()?;
    submit(dir.path(), &chain(20), "strict")?;
    require_finished(dir.path(), 2, "a 20-step run")
}

/// Serves for some seconds, then reads the last event of the only run. The journal can be
/// read only while no server holds it.
fn require_finished(dir: &Path, seconds: u64, stage: &str) -> TestResult {
    let mut server = Server::start(dir, "a")?;
    std::thread::sleep(Duration::from_secs(seconds));
    server.require_running(stage)?;
    server.health()?;
    drop(server);
    match last_event(dir)? {
        Some(JournalEvent::RunFinished { .. }) => Ok(()),
        other => Err(format!("{stage} did not finish; its last event is {other:?}").into()),
    }
}

fn last_event(dir: &Path) -> TestResult<Option<JournalEvent>> {
    let journal = FjallJournal::open(dir.join("db"), None)?;
    let mut run = None;
    let rows = std::num::NonZeroUsize::MAX;
    journal.try_for_each_startup_run_bounded(rows, rows, |found| {
        run = Some(found);
        Ok::<(), vb_storage::JournalError>(())
    })?;
    let run = run.ok_or("the submission left no run")?;
    Ok(journal.events_for_run(run.run)?.pop())
}

fn signal(server: &Server, name: &str) -> TestResult {
    let status = Command::new("kill")
        .arg(name)
        .arg(server.child.id().to_string())
        .status()?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| "kill failed".into())
}

#[test]
fn suspending_and_continuing_the_server_leaves_it_running() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut server = Server::start(dir.path(), "s")?;
    for _ in 0..10 {
        signal(&server, "-STOP")?;
        std::thread::sleep(Duration::from_millis(30));
        signal(&server, "-CONT")?;
        std::thread::sleep(Duration::from_millis(30));
        server.require_running("suspend and continue")?;
    }
    server.health()
}

#[test]
fn exhausting_file_descriptors_refuses_clients_and_then_recovers() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut server = Server::start_limited(dir.path(), "s", Some(64))?;
    let mut held = Vec::new();
    for _ in 0..100 {
        if let Ok(stream) = std::os::unix::net::UnixStream::connect(&server.socket) {
            held.push(stream);
        }
    }
    std::thread::sleep(Duration::from_millis(500));
    server.require_running("descriptor exhaustion")?;
    drop(held);
    std::thread::sleep(Duration::from_millis(500));
    server.require_running("recovery from descriptor exhaustion")?;
    server.health()
}

/// A peer may give its own socket any address the kernel takes. The longest
/// path fills all 108 bytes and leaves no room for the closing zero.
#[test]
fn a_client_with_any_own_address_is_served() -> TestResult {
    use rustix::net::{AddressFamily, SocketAddrUnix, SocketType, bind, connect, socket};
    let dir = tempfile::tempdir()?;
    let mut server = Server::start(dir.path(), "s")?;
    let path = |length: usize| -> TestResult<SocketAddrUnix> {
        let base = dir.path().to_str().ok_or("temp path")?;
        let fill = length
            .checked_sub(base.len() + 1)
            .ok_or("temp path length")?;
        Ok(SocketAddrUnix::new(format!("{base}/{}", "p".repeat(fill)))?)
    };
    let own = [
        ("unnamed", None),
        ("path of 107 bytes", Some(path(107)?)),
        ("path of 108 bytes", Some(path(108)?)),
        (
            "abstract",
            Some(SocketAddrUnix::new_abstract_name(b"vb-peer")?),
        ),
        (
            "longest abstract",
            Some(SocketAddrUnix::new_abstract_name(&[7; 107])?),
        ),
        (
            "abstract with zeros",
            Some(SocketAddrUnix::new_abstract_name(b"\0vb\0")?),
        ),
    ];
    for (name, address) in own {
        let peer = socket(AddressFamily::UNIX, SocketType::STREAM, None)?;
        if let Some(address) = address {
            bind(&peer, &address)?;
        }
        connect(&peer, &SocketAddrUnix::new(&server.socket)?)?;
        let mut peer = std::os::unix::net::UnixStream::from(peer);
        peer.set_read_timeout(Some(Duration::from_secs(5)))?;
        let sent = peer.write_all(&vb_ipc::encode_frame(IpcCommand::Health, 0, 9, &[])?);
        let header = vb_ipc::read_frame_header(&mut peer);
        if header.is_err() {
            std::thread::sleep(Duration::from_millis(500));
        }
        server.require_running(name)?;
        sent?;
        check_assert_eq!(header?.correlation, 9, "{name}");
    }
    server.health()
}

fn ask(client: &mut IpcClient, command: IpcCommand, payload: &IpcPayload) -> TestResult<Reply> {
    client.send_command(command, 11, payload)?;
    let (header, reply) = client.recv_response(MaxPayloadBytes::DEFAULT)?;
    check_assert_eq!((header.command, header.correlation), (command, 11));
    Ok(reply)
}

#[test]
fn a_full_table_of_silent_clients_does_not_lock_anyone_out() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut server = Server::start(dir.path(), "s")?;
    let mut silent = Vec::new();
    for _ in 0..300 {
        silent.push(std::os::unix::net::UnixStream::connect(&server.socket)?);
    }
    for _ in 0..3 {
        server.health()?;
    }
    server.require_running("a full table")
}

/// The clients in line were announced once. Nobody connects after descriptors
/// come back, so the server has to return to them by itself.
#[test]
fn clients_in_line_are_served_when_descriptors_come_back() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut server = Server::start_limited(dir.path(), "s", Some(64))?;
    let mut line = Vec::new();
    for _ in 0..100 {
        line.push(std::os::unix::net::UnixStream::connect(&server.socket)?);
    }
    std::thread::sleep(Duration::from_millis(500));
    server.require_running("descriptor exhaustion")?;
    let mut last = line.pop().ok_or("client")?;
    drop(line);
    last.set_read_timeout(Some(Duration::from_secs(5)))?;
    last.write_all(&vb_ipc::encode_frame(IpcCommand::Health, 0, 3, &[])?)?;
    check_assert_eq!(vb_ipc::read_frame_header(&mut last)?.correlation, 3);
    Ok(())
}

const QUESTION: &str = "version: velvet-ballistics/v1\nname: question\nwhen: {manual: {}}\nsteps:\n  - id: first\n    set: {output: first_value, value: '7'}\n  - id: asked\n    ask: {prompt: '$first'}\n  - id: done\n    finish: {result: '$asked'}\n";

fn submit_question(dir: &Path) -> TestResult<vb_core::RunId> {
    let source = dir.join("question.yaml");
    let input = dir.join("question.bin");
    std::fs::write(&source, QUESTION)?;
    std::fs::write(&input, [])?;
    let output = Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .arg("submit")
        .arg(&source)
        .args(["--durability", "strict", "--input-bin"])
        .arg(&input)
        .arg("--db")
        .arg(dir.join("db"))
        .output()?;
    let text = String::from_utf8(output.stdout)?;
    let run = text
        .lines()
        .find_map(|line| line.strip_prefix("submitted run "))
        .ok_or_else(|| format!("{text}{}", String::from_utf8_lossy(&output.stderr)))?;
    Ok(vb_core::RunId::new(run.trim().parse()?))
}

fn until<T>(mut look: impl FnMut() -> TestResult<Option<T>>) -> TestResult<T> {
    let started = Instant::now();
    while started.elapsed() < START_LIMIT {
        if let Some(found) = look()? {
            return Ok(found);
        }
        std::thread::sleep(POLL);
    }
    Err("the server never got there".into())
}

fn foreign_ticket(run: vb_core::RunId) -> vb_core::ActionTicket {
    vb_core::ActionTicket {
        run,
        step: vb_core::StepIdx::ZERO,
        seq: vb_core::ids::SeqNo::new(1),
        action: vb_core::ActionId::new(1),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 1,
        capacity: 1,
        fencing_token: 1,
    }
}

fn gate_approval() -> TestResult<vb_core::manual_gate::GateDecisionInput> {
    use vb_core::manual_gate::{ApproverId, ApproverRole, GateDecision, GateDigest, GateId};
    Ok(vb_core::manual_gate::GateDecisionInput {
        gate: GateId::new(1),
        decision: GateDecision::Approve,
        approver: ApproverId::new("approver".into()).ok_or("approver")?,
        approver_role: ApproverRole::new("operator".into()).ok_or("role")?,
        requester: ApproverId::new("requester".into()).ok_or("requester")?,
        reason: None,
        evidence_shown: false,
        evidence_bundle_digest: GateDigest::ZERO,
        delegated_to: None,
        break_glass_justification: None,
        decided_at_ms: 0,
    })
}

/// The commands no other test sends to a real server process.
#[test]
fn a_live_run_answers_every_inspection_and_control_command() -> TestResult {
    let dir = tempfile::tempdir()?;
    let run_id = submit_question(dir.path())?;
    let mut server = Server::start(dir.path(), "s")?;
    let mut client = server.client()?;
    let pending = IpcPayload::InspectPendingAsk { run_id };
    until(|| {
        let reply = ask(&mut client, IpcCommand::InspectPendingAsk, &pending)?;
        Ok(matches!(reply, Reply::PendingAsk { .. }).then_some(()))
    })?;

    let run = run_id.get();
    let inspect = IpcPayload::InspectRun { run_id };
    let reply = ask(&mut client, IpcCommand::InspectRun, &inspect)?;
    check_assert_eq!(reply, Reply::Inspected { run_id: run });
    let list = IpcPayload::ListEvents {
        run_id,
        from_sequence: 0,
    };
    let Reply::Events { events } = ask(&mut client, IpcCommand::ListEvents, &list)? else {
        return Err("events expected".into());
    };
    let drain = IpcPayload::DrainTrace {
        run_id,
        max_records: u32::MAX,
    };
    let reply = ask(&mut client, IpcCommand::DrainTrace, &drain)?;
    let count = u32::try_from(events.len())?;
    check_condition!(count > 0);
    check_assert_eq!(reply, Reply::TraceCount { count });

    let ticket = foreign_ticket(run_id);
    let complete = IpcPayload::CompleteActionTicket {
        ticket,
        output: Vec::new(),
    };
    let reply = ask(&mut client, IpcCommand::CompleteAction, &complete)?;
    check_assert_eq!(reply, Reply::BadRequest);
    let fail = IpcPayload::FailActionTicket {
        ticket,
        error: Vec::new(),
    };
    let reply = ask(&mut client, IpcCommand::FailAction, &fail)?;
    check_assert_eq!(reply, Reply::BadRequest);
    let decide = IpcPayload::SubmitBoundGateDecision {
        run_id,
        input: gate_approval()?,
    };
    let reply = ask(&mut client, IpcCommand::SubmitBoundGateDecision, &decide)?;
    check_condition!(matches!(reply, Reply::RuntimeError { .. }), "{reply:?}");

    let cancel = IpcPayload::CancelRun { run_id };
    let reply = ask(&mut client, IpcCommand::CancelRun, &cancel)?;
    check_assert_eq!(reply, Reply::AcceptedRun { run_id: run });
    until(|| {
        let Reply::Events { events } = ask(&mut client, IpcCommand::ListEvents, &list)? else {
            return Err("events expected".into());
        };
        let cancelled = vb_ipc::IpcTraceEventKind::RunCancelled { run: run_id };
        Ok(events
            .iter()
            .any(|event| event.kind == cancelled)
            .then_some(()))
    })?;
    server.require_running("every command")
}

/// Regression: a run that never stops by itself wrote more rows than a start reads, and
/// from then on the database could not be served, or the run was set aside for good.
#[test]
fn a_run_that_fills_its_history_fails_and_the_database_stays_servable() -> TestResult {
    let dir = tempfile::tempdir()?;
    let endless = "version: velvet-ballistics/v1\nname: endless\nwhen:\n  manual: {}\nsteps:\n  \
        - id: a\n    set: {output: x, value: \"1\"}\n  \
        - id: r\n    repeat: {max_attempts: 65535, steps: [{id: b, set: {output: \"y1\", value: \"2\"}}]}\n  \
        - id: done\n    finish: {result: x}\n";
    submit(dir.path(), endless, "strict")?;
    let mut ended = false;
    for start in 0..20 {
        let mut server = Server::start(dir.path(), "a")?;
        std::thread::sleep(Duration::from_secs(5));
        server.require_running(&format!("start {start}"))?;
        drop(server);
        match last_event(dir.path())? {
            Some(JournalEvent::RunFailedEvent { seq, .. }) if seq.get() > 60_000 => ended = true,
            Some(event) if !matches!(event, JournalEvent::RunFailedEvent { .. }) => {}
            other => return Err(format!("the run ended with {other:?}").into()),
        }
        if ended {
            break;
        }
    }
    ended
        .then_some(())
        .ok_or_else(|| "the run did not end".into())
}

#[test]
fn vb124_cancel_uses_custom_socket_not_offline_db() -> TestResult {
    let dir = tempfile::tempdir()?;
    let run_id = submit_question(dir.path())?;
    let server = Server::start(dir.path(), "custom.sock")?;
    let mut client = server.client()?;
    until(|| {
        let reply = ask(
            &mut client,
            IpcCommand::InspectPendingAsk,
            &IpcPayload::InspectPendingAsk { run_id },
        )?;
        Ok(matches!(reply, Reply::PendingAsk { .. }).then_some(()))
    })?;
    let db = dir.path().join("db");
    let id = run_id.get().to_string();
    let wrong = Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .args(["cancel", &id, "--db"])
        .arg(&db)
        .arg("--socket")
        .arg(db.with_extension("sock"))
        .output()?;
    check_assert_eq!(wrong.status.code(), Some(6));
    vb(
        &["cancel", &id],
        &[("--db", &db), ("--socket", &server.socket)],
    )?;
    until(|| {
        let list = IpcPayload::ListEvents {
            run_id,
            from_sequence: 0,
        };
        let Reply::Events { events } = ask(&mut client, IpcCommand::ListEvents, &list)? else {
            return Err("events expected".into());
        };
        let cancelled = vb_ipc::IpcTraceEventKind::RunCancelled { run: run_id };
        Ok(events
            .iter()
            .any(|event| event.kind == cancelled)
            .then_some(()))
    })?;
    server.health()
}

#[test]
fn vb124_storage_failure_is_not_a_socket_failure() -> TestResult {
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("file");
    std::fs::write(&db, b"not a directory")?;
    let output = Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .args(["ipc-serve", "--db"])
        .arg(db)
        .arg("--socket")
        .arg(dir.path().join("s"))
        .output()?;
    check_assert_eq!(output.status.code(), Some(5));
    check_condition!(String::from_utf8(output.stderr)?.contains("error opening journal"));
    Ok(())
}

#[test]
fn vb124_blocked_stderr_does_not_stall_service_or_shutdown() -> TestResult {
    use std::os::{fd::OwnedFd, unix::net::UnixStream};
    let dir = tempfile::tempdir()?;
    let socket = dir.path().join("busy");
    // A known refused run forces a diagnostic before the server can bind.
    let run = submit_question(dir.path())?;
    FjallJournal::open(dir.path().join("db"), None)?.inject_damaged_run_inputs(run)?;
    let (_unread, mut sink) = UnixStream::pair()?;
    sink.set_nonblocking(true)?;
    loop {
        match sink.write(&[0; 4096]) {
            Ok(0) => return Err("closed stderr".into()),
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(e) => return Err(e.into()),
        }
    }
    sink.set_nonblocking(false)?;
    let child = Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .args(["ipc-serve", "--db"])
        .arg(dir.path().join("db"))
        .arg("--socket")
        .arg(&socket)
        .stdout(Stdio::null())
        .stderr(Stdio::from(OwnedFd::from(sink)))
        .spawn()?;
    let mut server = Server { child, socket };
    until(|| {
        server.require_running("startup")?;
        Ok(server.health().is_ok().then_some(()))
    })?;
    server.health()?;
    check_condition!(
        Command::new("kill")
            .args(["-TERM", &server.child.id().to_string()])
            .status()?
            .success()
    );
    let status = until(|| Ok(server.child.try_wait()?))?;
    check_condition!(status.success());
    Ok(())
}

#[path = "ipc_serve_availability/submission_outcomes.rs"]
mod submission_outcomes;

fn close_and_read_reporter(mut server: Server) -> TestResult<String> {
    signal(&server, "-TERM")?;
    let status = until(|| Ok(server.child.try_wait()?))?;
    let mut log = String::new();
    let mut stderr = server.child.stderr.take().ok_or("missing reporter pipe")?;
    std::io::Read::read_to_string(&mut stderr, &mut log)?;
    check_condition!(status.success(), "shutdown failed: {status}: {log}");
    Ok(log)
}

#[test]
fn vb124_two_servers_isolate_reporters_through_close_and_restart() -> TestResult {
    let clean = tempfile::tempdir()?;
    let damaged = tempfile::tempdir()?;
    let run = submit_question(damaged.path())?;
    FjallJournal::open(damaged.path().join("db"), None)?.inject_damaged_run_inputs(run)?;
    let healthy = Server::start(clean.path(), "clean")?;
    let noisy = Server::start(damaged.path(), "damaged")?;
    healthy.health()?;
    let warning = format!(
        "run {} was not resumed and stays as it is in the journal:",
        run.get()
    );
    let log = close_and_read_reporter(noisy)?;
    check_assert_eq!(log.matches(&warning).count(), 1, "{log}");
    healthy.health()?;
    let restarted = Server::start(damaged.path(), "restarted")?;
    let isolated = close_and_read_reporter(healthy)?;
    check_condition!(!isolated.contains(&warning), "{isolated}");
    restarted.health()?;
    let again = close_and_read_reporter(restarted)?;
    check_assert_eq!(again.matches(&warning).count(), 1, "{again}");
    Ok(())
}

#[path = "ipc_serve_availability/trace_overflow.rs"]
mod trace_overflow;

#[path = "ipc_serve_availability/slow_reader.rs"]
mod slow_reader;
