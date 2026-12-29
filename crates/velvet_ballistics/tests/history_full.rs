#![forbid(unsafe_code)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;
#[path = "support/journal_guard.rs"]
mod journal_guard;
use std::{num::NonZeroUsize, path::Path, process::Command, sync::Arc, time::Duration};
use vb_core::{CapabilitySet, RunId, RuntimePolicy};
use vb_ipc::{
    IpcCommand, IpcPayload, MaxPayloadBytes,
    client::IpcClient,
    server::{IpcResponse, IpcServer},
};
use vb_runtime::{runtime::Runtime, shard::RetryWithheld};
use vb_storage::{FjallJournal, JournalWriterQueue, StorageLimits};
type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(5);
const CLI: &str = env!("CARGO_BIN_EXE_velvet-ballistics");
const ENDLESS: &str = r#"version: velvet-ballistics/v1
name: endless
when:
  manual: {}
steps:
  - id: a
    set: {output: x, value: "1"}
  - id: r
    repeat: {max_attempts: 65535, steps: [{id: b, set: {output: "y1", value: "2"}}]}
  - id: done
    finish: {result: x}
"#;

fn exhaust(db: &Path) -> TestResult<Runtime> {
    let journal = Arc::new(FjallJournal::open(db, None)?);
    let queue = Arc::new(JournalWriterQueue::new(1024, 64, StorageLimits::DEFAULT)?);
    let sink =
        vb_runtime::journal::RuntimeJournalConfig::new(vb_storage::DurabilityProfile::Journaled)
            .shared_journal(journal.clone(), queue.clone())?;
    let mut runtime = Runtime::new(NonZeroUsize::MIN, Default::default(), sink)
        .map_err(|error| format!("configuration: {error:?}"))?;
    let workflow =
        vb_compile::compile_workflow(ENDLESS.as_bytes()).map_err(|e| format!("{e:?}"))?;
    vb_storage::submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &[])?;
    runtime.submit_direct_with_inputs_grants_and_contracts(
        RUN,
        workflow,
        Box::from([]),
        CapabilitySet::empty(),
        Box::from([]),
    )?;
    for _ in 0..vb_storage::MAX_RUN_EVENTS {
        runtime.tick_all()?;
        queue.drain_all(&journal)?;
        if runtime.retry_withheld(RUN) == Some(RetryWithheld::HistoryFull) {
            return Ok(runtime);
        }
    }
    Err("did not hit history limit".into())
}

fn inspect_socket(socket: &Path, runtime: &mut Runtime) -> TestResult {
    let mut server = IpcServer::bind(socket)?;
    let mut client = IpcClient::connect(socket)?;
    client.set_read_timeout(Some(Duration::from_secs(1)))?;
    client.send_command(
        IpcCommand::InspectRun,
        7,
        &IpcPayload::InspectRun { run_id: RUN },
    )?;
    for _ in 0..8 {
        check_condition!(server.poll_once(runtime, Some(Duration::from_millis(5)))?);
    }
    let (header, response) = client.recv_response(MaxPayloadBytes::DEFAULT)?;
    check_assert_eq!(header.correlation, 7);
    check_assert_eq!(
        response,
        IpcResponse::RuntimeError {
            message: "history full: cannot redrive, use retry --from-start".into(),
        }
    );
    Ok(())
}

#[test]
fn history_full_is_visible_over_socket_and_after_closing_the_server() -> TestResult {
    let _guard = journal_guard::acquire()?;
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("db");
    let mut runtime = exhaust(&db)?;
    inspect_socket(&dir.path().join("server.sock"), &mut runtime)?;
    drop(runtime);
    check_redrive_refusal(&db)?;
    for args in [vec!["inspect", "5"], vec!["inspect", "5", "--emit", "yaml"]] {
        let output = Command::new(CLI).args(args).arg("--db").arg(&db).output()?;
        check_condition!(output.status.success(), "{output:?}");
        let text = String::from_utf8(output.stdout)?;
        check_condition!(
            text.contains("history full") && text.contains("--from-start"),
            "{text}"
        );
    }
    Ok(())
}

fn check_redrive_refusal(db: &Path) -> TestResult {
    let before = FjallJournal::open(db, None)?.events_for_run_full(RUN)?;
    check_condition!(matches!(
        before.last(),
        Some(vb_storage::JournalEvent::RunFailedEvent { .. })
    ));
    let output = Command::new(CLI)
        .args(["retry", "5", "--step", "0", "--db"])
        .arg(db)
        .output()?;
    check_condition!(!output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stderr)?;
    check_condition!(
        text.contains("history full") && text.contains("--from-start"),
        "{text}"
    );
    let after = FjallJournal::open(db, None)?.events_for_run_full(RUN)?;
    check_condition!(before == after, "redrive refusal changed history");
    Ok(())
}
