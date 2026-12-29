//! Replay ServerExit with a real service tick, registered signal handler, and durable queue.
use super::*;
use crate::ipc_serve::{DRAIN_OBSERVATIONS, IpcReporter};
use std::process::ExitCode;
use vb_runtime::{RuntimeError, queries::CommandOutcome};

const ROWS: &str = include_str!("../../tests/fixtures/server_exit.txt");
const CHILD: &str = "VB_TEST_SERVER_EXIT_ROW";

#[test]
fn server_exit_tlc_replays_real_drain() -> TestResult {
    if let Ok(row) = std::env::var(CHILD) {
        return replay(&row);
    }
    let (_, module) = module_path!().split_once("::").ok_or("module")?;
    let name = format!("{module}::server_exit_tlc_replays_real_drain");
    let mut cases = std::collections::BTreeSet::new();
    for row in ROWS.lines() {
        let [trigger, fault, _, _, _, _] = fields(row)?;
        check_condition!(cases.insert((trigger, fault)));
        let output = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", &name, "--nocapture"])
            .env(CHILD, row)
            .output()?;
        let out = String::from_utf8(output.stdout)?;
        let err = String::from_utf8(output.stderr)?;
        check_condition!(
            output.status.success() && out.contains("1 passed"),
            "{row}: {out} {err}"
        );
        check_assert_eq!(
            out.matches("shutdown completed after signal").count(),
            usize::from(trigger == "Signal" && fault == "0")
        );
        check_assert_eq!(
            err.matches("IPC shutdown after signal failed").count(),
            usize::from(trigger == "Signal" && fault == "1")
        );
        check_assert_eq!(
            err.matches("IPC shutdown after service failure also failed")
                .count(),
            usize::from(trigger == "Fatal" && fault == "1")
        );
    }
    check_assert_eq!(cases.len(), 4);
    Ok(())
}

fn fields(row: &str) -> TestResult<[&str; 6]> {
    row.split('|')
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| format!("invalid row {row}").into())
}

fn replay(row: &str) -> TestResult {
    let [trigger, fault, attempts, result, depth, stored] = fields(row)?;
    check_condition!(matches!(trigger, "Fatal" | "Signal") && matches!(fault, "0" | "1"));
    let dir = tempfile::Builder::new().prefix("se").tempdir()?;
    let mut session = at_ask(dir.path())?;
    let reporter = IpcReporter::new()?;
    if trigger == "Fatal" {
        // Different error from the drain failure: replacing the primary is observable.
        session.runtime.submit_direct(RUN, scalar_ask_workflow()?)?;
    }
    if fault == "1" {
        session.runtime.kill_run(RunId::new(99_999))?;
    }
    acknowledge_cancel(&mut session)?;
    let terminate = register_termination_signals()?;
    check_condition!(shutdown_on_signal(&terminate, &mut session.runtime, &reporter).is_none());
    check_condition!(DRAIN_OBSERVATIONS.with_borrow(Vec::is_empty));
    let actual = if trigger == "Signal" {
        signal_hook::low_level::raise(signal_hook::consts::SIGTERM)?;
        let code = shutdown_on_signal(&terminate, &mut session.runtime, &reporter)
            .ok_or("signal missed")?;
        if code == ExitCode::SUCCESS {
            "Success"
        } else {
            check_assert_eq!(code, ExitCode::FAILURE);
            "Missing"
        }
    } else {
        let turn = session.service.turn_or_drain(
            &mut session.server,
            &mut session.runtime,
            &mut session.resolver,
            &reporter,
        );
        check_condition!(
            matches!(
                turn,
                Err(IpcServiceError::Runtime(RuntimeError::RunAlreadyExists))
            ),
            "{turn:?}"
        );
        "Duplicate"
    };
    check_assert_eq!(actual, result);
    let calls = DRAIN_OBSERVATIONS.take();
    check_assert_eq!(calls.len(), attempts.parse::<usize>()?);
    match (fault, calls.as_slice()) {
        ("0", [Ok(1)]) | ("1", [Err(RuntimeError::RunNotFound)]) => (),
        _ => return Err(format!("{row}: unexpected attempts {calls:?}").into()),
    }
    check_assert_eq!(
        session
            .runtime
            .pending_boundary_snapshot(4)
            .command_queue_depth(),
        depth.parse::<usize>()?
    );
    let outcome = session.runtime.command_outcome(RUN, Some(11));
    check_assert_eq!(
        outcome,
        if fault == "1" {
            CommandOutcome::Queued
        } else {
            CommandOutcome::Applied
        }
    );
    drop(session);
    let journal = vb_storage::FjallJournal::open(&dir.path().join("db"), None)?;
    let events = journal.events_for_run_full(RUN)?;
    let cancelled = events
        .iter()
        .filter(|e| matches!(e, JournalEvent::RunCancelled {run, ..} if *run == RUN))
        .count();
    check_assert_eq!(cancelled, stored.parse::<usize>()?);
    Ok(())
}
