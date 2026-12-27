//! The real server starts and serves whatever one stored run looks like.
#![forbid(unsafe_code)]

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use vb_core::RunId;
use vb_ipc::MaxPayloadBytes;
use vb_ipc::client::IpcClient;
use vb_storage::{EventSeq, FjallJournal, JournalEvent, RecordKind};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const PROGRAM: &str = env!("CARGO_BIN_EXE_velvet-ballistics");
const START_LIMIT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(20);
const ONE_STEP: &str = "version: velvet-ballistics/v1\nname: one\nwhen:\n  manual: {}\nsteps:\n  - id: s0\n    set:\n      output: v0\n      value: \"1\"\n  - id: done\n    finish:\n      result: v0\n";

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        if self.0.kill().is_ok() {
            drop(self.0.wait());
        }
    }
}

fn answers(socket: &Path) -> TestResult {
    let mut client = IpcClient::connect(socket)?;
    client.set_read_timeout(Some(Duration::from_secs(5)))?;
    client.health(1)?;
    client.recv_response(MaxPayloadBytes::DEFAULT)?;
    Ok(())
}

/// Serves the database until it answers and had time to finish its short runs.
/// Returns what the server said on its error stream.
fn serve(dir: &Path, name: &str) -> TestResult<String> {
    let socket = dir.join(name);
    let mut server = Server(
        Command::new(PROGRAM)
            .args(["ipc-serve", "--socket"])
            .arg(&socket)
            .arg("--db")
            .arg(dir.join("db"))
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?,
    );
    let started = Instant::now();
    let mut answered = false;
    while !answered && started.elapsed() < START_LIMIT && server.0.try_wait()?.is_none() {
        std::thread::sleep(POLL);
        answered = answers(&socket).is_ok();
    }
    std::thread::sleep(Duration::from_millis(500));
    let status = server.0.try_wait()?;
    server.0.kill()?;
    server.0.wait()?;
    let mut said = String::new();
    if let Some(mut stream) = server.0.stderr.take() {
        stream.read_to_string(&mut said)?;
    }
    if answered && status.is_none() {
        Ok(said)
    } else {
        Err(format!("the server did not keep serving: {status:?}: {said}").into())
    }
}

fn submit(dir: &Path, durability: &str) -> TestResult {
    submit_source(dir, durability, ONE_STEP)
}

fn submit_source(dir: &Path, durability: &str, workflow: &str) -> TestResult {
    let (source, input) = (dir.join("one.yaml"), dir.join("input.bin"));
    std::fs::write(&source, workflow)?;
    std::fs::write(&input, [])?;
    let output = Command::new(PROGRAM)
        .arg("submit")
        .arg(&source)
        .args(["--durability", durability, "--input-bin"])
        .arg(&input)
        .arg("--db")
        .arg(dir.join("db"))
        .output()?;
    if output.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&output.stderr).into())
}

fn stored_runs(journal: &FjallJournal) -> TestResult<Vec<RunId>> {
    let headers = journal.run_headers()?;
    Ok(headers.iter().map(|header| header.run).collect())
}

fn finished(journal: &FjallJournal, run: RunId) -> TestResult<bool> {
    let events = journal.events_for_run_full(run)?;
    Ok(matches!(
        events.last(),
        Some(JournalEvent::RunFinished { .. })
    ))
}

#[test]
fn damaged_runs_are_named_and_every_other_run_is_finished() -> TestResult {
    let dir = tempfile::tempdir()?;
    let db = dir.path().join("db");
    for durability in ["strict", "strict", "journaled", "strict", "journaled"] {
        submit(dir.path(), durability)?;
    }
    let runs = {
        let journal = FjallJournal::open(&db, None)?;
        let runs = stored_runs(&journal)?;
        let [_, row, _, inputs, _] = <[RunId; 5]>::try_from(runs.clone()).map_err(|_| "runs")?;
        journal.inject_raw_event(row, EventSeq::new(1), RecordKind::RunAdmission, &[0; 40])?;
        journal.inject_damaged_run_inputs(inputs)?;
        runs
    };
    for socket in ["a", "b"] {
        let said = serve(dir.path(), socket)?;
        for (place, run) in runs.iter().enumerate() {
            let named = said.contains(&format!("run {} was not resumed", run.get()));
            if named != matches!(place, 1 | 3) || said.contains("append failed") {
                return Err(format!("run {run:?} named {named}: {said}").into());
            }
        }
    }
    let journal = FjallJournal::open(&db, None)?;
    for place in [0, 2, 4] {
        let run = *runs.get(place).ok_or("run")?;
        if !finished(&journal, run)? {
            return Err(format!("run {run:?} was not served").into());
        }
    }
    Ok(())
}

#[test]
fn long_runs_are_finished_and_not_set_aside() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut workflow =
        String::from("version: velvet-ballistics/v1\nname: long\nwhen:\n  manual: {}\nsteps:\n");
    for step in 0..400 {
        workflow.push_str(&format!(
            "  - id: s{step}\n    set:\n      output: v{step}\n      value: \"1\"\n"
        ));
    }
    workflow.push_str("  - id: done\n    finish:\n      result: v0\n");
    for durability in ["strict", "journaled"] {
        submit_source(dir.path(), durability, &workflow)?;
    }
    let said = serve(dir.path(), "a")?;
    let journal = FjallJournal::open(dir.path().join("db"), None)?;
    for run in stored_runs(&journal)? {
        if !finished(&journal, run)? {
            return Err(format!("run {run:?} was not served: {said}").into());
        }
    }
    Ok(())
}
