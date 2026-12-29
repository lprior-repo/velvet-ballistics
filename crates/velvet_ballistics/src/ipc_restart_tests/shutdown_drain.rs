//! The client has its real socket reply but the shard has not seen the cancel.
use super::super::{IpcServiceError, register_termination_signals, shutdown_on_signal};
use super::*;
use vb_ipc::{IpcCommand, IpcPayload};
use vb_storage::JournalEvent;

const RUN: RunId = RunId::new(8_601);

fn pending(dir: &std::path::Path, fatal: bool) -> TestResult<RestartSession> {
    let mut session = at_ask(dir)?;
    if fatal {
        // This invalid command fails the next tick ahead of the healthy cancel.
        session.runtime.kill_run(RunId::new(99_999))?;
    }
    acknowledge_cancel(&mut session)?;
    Ok(session)
}

fn at_ask(dir: &std::path::Path) -> TestResult<RestartSession> {
    let mut session = RestartSession::open(&dir.join("db"), &dir.join("s"))?;
    let workflow = scalar_ask_workflow()?;
    vb_storage::submit_artifact(
        &session.service.journal,
        &workflow,
        vb_core::RuntimePolicy::Strict,
    )?;
    let command = IpcCommand::SubmitRun;
    let payload = ask_submission_payload(command, RUN, &workflow, Vec::new())?;
    let (reply, alive) = session.request(command, 10, &payload)?;
    check_assert_eq!(reply, IpcResponse::AcceptedRun { run_id: RUN.get() });
    check_condition!(alive);
    check_condition!(
        session
            .runtime
            .lookup_pending_ask_ticket(RUN, StepIdx::new(1))
            .is_some()
    );
    Ok(session)
}

fn acknowledge_cancel(session: &mut RestartSession) -> TestResult {
    let payload = postcard::to_allocvec(&IpcPayload::CancelRun { run_id: RUN })?;
    let (reply, alive) =
        session.request_with_turn::<IpcResponse>(IpcCommand::CancelRun, 11, &payload, |s| {
            Ok(s.server.poll_once_with_resolver(
                &mut s.runtime,
                Some(Duration::from_millis(5)),
                Some(&mut s.resolver),
            )?)
        })?;
    check_assert_eq!(reply, IpcResponse::AcceptedRun { run_id: RUN.get() });
    check_condition!(alive);
    check_assert_eq!(
        session.runtime.command_outcome(RUN, Some(11)),
        vb_runtime::queries::CommandOutcome::Queued
    );
    let rows = session.service.journal.events_for_run_full(RUN)?;
    check_condition!(
        !rows
            .iter()
            .any(|row| matches!(row, JournalEvent::RunCancelled { .. }))
    );
    Ok(())
}

fn verify_reopen(dir: &std::path::Path, session: RestartSession) -> TestResult {
    check_assert_eq!(
        session.runtime.command_outcome(RUN, Some(11)),
        vb_runtime::queries::CommandOutcome::Applied
    );
    let pending = session.service.queue.pending_profile_counts()?;
    check_assert_eq!((pending.strict, pending.journaled), (0, 0));
    drop(session);
    let journal = vb_storage::FjallJournal::open(&dir.join("db"), None)?;
    let rows = journal.events_for_run_full(RUN)?;
    let count = rows
        .iter()
        .filter(|row| matches!(row, JournalEvent::RunCancelled { run, .. } if *run == RUN))
        .count();
    check_assert_eq!(count, 1);
    Ok(())
}

#[test]
fn fatal_turn_drains_acknowledged_cancel_without_hiding_failure() -> TestResult {
    let dir = tempfile::Builder::new().prefix("f").tempdir()?;
    let mut session = pending(dir.path(), true)?;
    let result = session.service.turn_or_drain(
        &mut session.server,
        &mut session.runtime,
        &mut session.resolver,
        &super::super::IpcReporter::new()?,
    );
    check_condition!(
        matches!(
            result,
            Err(IpcServiceError::Runtime(
                vb_runtime::RuntimeError::RunNotFound
            ))
        ),
        "{result:?}"
    );
    verify_reopen(dir.path(), session)
}

#[test]
fn real_sigterm_drains_acknowledged_cancel_before_exit() -> TestResult {
    const CHILD: &str = "VB_TEST_ISOLATED_SIGTERM_DRAIN";
    if std::env::var_os(CHILD).is_none() {
        let (_, module) = module_path!().split_once("::").ok_or("missing module")?;
        let name = format!("{module}::real_sigterm_drains_acknowledged_cancel_before_exit");
        let output = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", &name, "--nocapture"])
            .env(CHILD, "1")
            .output()?;
        check_condition!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let out = String::from_utf8(output.stdout)?;
        check_condition!(out.contains("1 passed"));
        check_condition!(out.contains("shutdown completed after signal (1 commands drained)"));
        return Ok(());
    }
    let dir = tempfile::Builder::new().prefix("t").tempdir()?;
    let mut session = pending(dir.path(), false)?;
    let reporter = super::super::IpcReporter::new()?;
    let terminate = register_termination_signals()?;
    check_condition!(shutdown_on_signal(&terminate, &mut session.runtime, &reporter).is_none());
    signal_hook::low_level::raise(signal_hook::consts::SIGTERM)?;
    check_assert_eq!(
        shutdown_on_signal(&terminate, &mut session.runtime, &reporter),
        Some(std::process::ExitCode::SUCCESS)
    );
    verify_reopen(dir.path(), session)
}

#[test]
fn vb124_service_exit_codes_follow_the_failure_domain() -> TestResult {
    use vb_runtime::RuntimeError;
    let storage = IpcServiceError::Storage(vb_storage::JournalError::SequenceOverflow);
    let journal = IpcServiceError::Runtime(RuntimeError::JournalPoisoned);
    let policy = IpcServiceError::Runtime(RuntimeError::UnsupportedDurabilityProfile {
        profile_debug: String::new(),
    });
    let runtime = IpcServiceError::Runtime(RuntimeError::RunNotFound);
    let ipc = IpcServiceError::Ipc(vb_ipc::server::IpcServerError::IncompleteFrame);
    for (failure, expected) in [
        (storage, 5),
        (journal, 5),
        (policy, 7),
        (runtime, 1),
        (ipc, 6),
    ] {
        check_assert_eq!(u8::from(failure.exit_code()), expected);
    }
    Ok(())
}

#[path = "server_exit.rs"]
mod server_exit;
