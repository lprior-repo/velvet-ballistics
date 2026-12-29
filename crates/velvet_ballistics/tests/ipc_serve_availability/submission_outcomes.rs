//! VB-182: a healthy server alone does not establish which submissions ran.
use super::{
    FjallJournal, IpcCommand, IpcPayload, JournalEvent, Path, Reply, Server, TestResult, ask,
    chain, store_without_durability, until,
};
use std::process::{Command, Output};
use vb_core::RunId;

fn submit_output(dir: &Path, mode: &str) -> TestResult<Output> {
    let source = dir.join("submission.yaml");
    let input = dir.join("input.bin");
    std::fs::write(&source, chain(2))?;
    std::fs::write(&input, [])?;
    Ok(Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .arg("submit")
        .arg(source)
        .args(["--durability", mode, "--input-bin"])
        .arg(input)
        .arg("--db")
        .arg(dir.join("db"))
        .output()?)
}

fn accepted(dir: &Path, mode: &str) -> TestResult<RunId> {
    let output = submit_output(dir, mode)?;
    check_condition!(output.status.success(), "{mode}: {output:?}");
    let text = String::from_utf8(output.stdout)?;
    let ids: Vec<_> = text
        .lines()
        .filter_map(|line| line.strip_prefix("submitted run "))
        .collect();
    let [id] = ids.as_slice() else {
        return Err(format!("expected one receipt: {text}").into());
    };
    let run = RunId::new(id.parse()?);
    check_assert_ne!(run.get(), 0);
    let db = FjallJournal::open(dir.join("db"), None)?;
    let rows = db.events_for_run_full(run)?;
    check_condition!(
        matches!(rows.first(), Some(JournalEvent::RunAccepted {run: found, ..}) if *found == run)
    );
    check_condition!(!rows.iter().any(|row| matches!(
        row,
        JournalEvent::StepStarted { .. } | JournalEvent::RunFinished { .. }
    )));
    Ok(run)
}

fn wait_for_finish(server: &Server, run_id: RunId) -> TestResult {
    let mut client = server.client()?;
    let list = IpcPayload::ListEvents {
        run_id,
        from_sequence: 0,
    };
    until(|| {
        let reply = ask(&mut client, IpcCommand::ListEvents, &list)?;
        let Reply::Events { events } = reply else {
            return Err(format!("run {run_id:?}: {reply:?}").into());
        };
        let done = vb_ipc::IpcTraceEventKind::RunFinished { run: run_id };
        Ok(events.iter().any(|event| event.kind == done).then_some(()))
    })
}

#[test]
fn none_has_no_receipt_or_header_even_beside_a_valid_submission() -> TestResult {
    let dir = tempfile::tempdir()?;
    let run = accepted(dir.path(), "strict")?;
    let db = dir.path().join("db");
    let before = FjallJournal::open(&db, None)?.run_headers()?;
    check_assert_eq!(before.iter().map(|row| row.run).collect::<Vec<_>>(), [run]);
    let output = submit_output(dir.path(), "none")?;
    check_assert_eq!(output.status.code(), Some(2));
    check_condition!(output.stdout.is_empty(), "unexpected receipt: {output:?}");
    check_condition!(
        String::from_utf8(output.stderr)?.contains("durability none cannot be submitted")
    );
    check_assert_eq!(FjallJournal::open(&db, None)?.run_headers()?, before);
    Ok(())
}

#[test]
fn only_durable_receipt_ids_finish_beside_a_legacy_none_header() -> TestResult {
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("db");
    store_without_durability(&db, &chain(1))?;
    let legacy = RunId::new(1);
    let header = FjallJournal::open(&db, None)?
        .run_header(legacy)?
        .ok_or("missing legacy header")?;
    let strict = accepted(dir.path(), "strict")?;
    let journaled = accepted(dir.path(), "journaled")?;
    check_assert_ne!(strict, journaled);
    let mut server = Server::start(dir.path(), "outcomes")?;
    wait_for_finish(&server, strict)?;
    wait_for_finish(&server, journaled)?;
    server.health()?;
    super::signal(&server, "-TERM")?;
    let exit = until(|| Ok(server.child.try_wait()?))?;
    check_condition!(exit.success(), "journal flush failed: {exit}");
    drop(server);
    let journal = FjallJournal::open(&db, None)?;
    check_assert_eq!(journal.run_header(legacy)?, Some(header));
    check_condition!(journal.events_for_run_full(legacy)?.is_empty());
    for id in [strict, journaled] {
        let rows = journal.events_for_run_full(id)?;
        check_condition!(
            matches!(rows.last(),Some(JournalEvent::RunFinished{run,..}) if *run == id),
            "{id:?}: {rows:?}"
        );
    }
    Ok(())
}
