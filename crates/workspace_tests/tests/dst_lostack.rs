#![forbid(unsafe_code)]
//! Suppress a successful flush report after retirement. Recover every prefix
//! in the parent and compare the client ledger with all persisted rows.

#[path = "dst/oracle.rs"]
mod oracle;

use std::{
    env, fs,
    io::Write,
    path::Path,
    process::{self, Command, Stdio},
    time::Duration,
};
use vb_core::{ActionId, RunId, StepIdx};
use vb_storage::{
    EventSeq, FjallJournal, JournalError, JournalEvent, JournalWriterQueue, StorageLimits,
};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(73);
const OP: &str = "VB_LOSTACK_CHILD";
const MARKER: &str = ".lostack-worker";

#[track_caller]
fn compare<T: PartialEq + std::fmt::Debug>(actual: T, expected: T) -> Result {
    if actual != expected {
        return Err(format!(
            "{} expected {expected:?}, got {actual:?}",
            std::panic::Location::caller()
        )
        .into());
    }
    Ok(())
}

fn event(seq: u64, action: u16) -> JournalEvent {
    JournalEvent::ActionFailedEvent {
        run: RUN,
        seq: EventSeq::new(seq),
        step: StepIdx::new(1),
        action: ActionId::new(action),
        attempt: 1,
    }
}

fn check_store(journal: &FjallJournal, dir: &Path, count: u64) -> Result<Vec<Vec<u8>>> {
    let expected: Vec<_> = (0..count).map(|seq| event(seq, 2)).collect();
    compare(&journal.events_for_run_full(RUN)?, &expected)?;
    compare(journal.events_for_run(RUN)?, expected)?;
    let mut rows = Vec::new();
    for seq in 0..count {
        let bytes = journal
            .get_event_bytes(RUN, EventSeq::new(seq))?
            .ok_or("missing bytes")?;
        compare(&bytes, &fs::read(dir.join(format!("row-{seq}")))?)?;
        rows.push(bytes);
    }
    compare(journal.get_event_bytes(RUN, EventSeq::new(count))?, None)?;
    Ok(rows)
}

fn snapshot(journal: &FjallJournal, seq: u64) -> Result {
    let bytes = journal
        .get_event_bytes(RUN, EventSeq::new(seq))?
        .ok_or("missing row")?;
    let mut file = fs::File::create_new(format!("row-{seq}"))?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    Ok(())
}

fn check_queue(queue: &JournalWriterQueue, rows: usize) -> Result {
    let counts = queue.pending_profile_counts()?;
    let high = queue.pending_high_water_for_run(RUN)?.map(|seq| seq.get());
    let op = env::var(OP)?;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(format!("{op}-queue.txt"))?;
    writeln!(file, "{} {} {high:?}", counts.journaled, counts.strict)?;
    compare((counts.journaled, counts.strict), (rows, 0))?;
    compare(high, (rows > 0).then_some(3))
}

fn flush(
    journal: &FjallJournal,
    queue: &JournalWriterQueue,
    rows: usize,
    remaining: usize,
) -> Result {
    let report = queue.flush_batch_durable(journal)?;
    compare((report.drained, report.written), (rows, rows))?;
    check_queue(queue, remaining)
}

fn ack(sequences: &[u8]) -> Result {
    let mut ledger = fs::OpenOptions::new().append(true).open("acks")?;
    ledger.write_all(sequences)?;
    ledger.sync_all()?;
    Ok(())
}

fn worker(op: &str) -> Result {
    compare(fs::read_to_string(MARKER)?, op.to_owned())?;
    fs::remove_file(MARKER)?;
    let first = matches!(op, "before" | "lose");
    let prior = match op {
        "before" | "lose" => 0,
        "conflict" | "retry" => 3,
        "verify" => 4,
        _ => return Err("unknown operation".into()),
    };
    let journal = FjallJournal::open(Path::new("journal"), None)?;
    let queue = JournalWriterQueue::new(4, 2, StorageLimits::DEFAULT)?;
    let dir = Path::new(".");
    check_store(&journal, dir, prior)?;
    check_queue(&queue, 0)?;
    if op == "verify" {
        return flush(&journal, &queue, 0, 0);
    }
    if first {
        queue.enqueue_journaled(event(0, 2))?;
    }
    queue.enqueue_journaled_batch(vec![
        event(1, 2),
        event(2, if op == "conflict" { 3 } else { 2 }),
    ])?;
    queue.enqueue_journaled(event(3, 2))?;
    check_queue(&queue, if first { 4 } else { 3 })?;
    if op == "before" {
        process::exit(86);
    }
    if first {
        flush(&journal, &queue, 1, 3)?;
        snapshot(&journal, 0)?;
        check_store(&journal, dir, 1)?;
        ack(&[0])?;
    }
    if op == "conflict" {
        match queue.flush_batch_durable(&journal) {
            Err(JournalError::DuplicateEvent { run, seq }) => {
                compare((run, seq), (RUN, EventSeq::new(2)))?
            }
            other => {
                return Err(format!("expected duplicate at run 73 seq 2, got {other:?}").into());
            }
        }
        check_queue(&queue, 3)?;
        check_store(&journal, dir, 3)?;
        return Ok(());
    }
    flush(&journal, &queue, 2, 1)?;
    if op == "lose" {
        snapshot(&journal, 1)?;
        snapshot(&journal, 2)?;
        check_store(&journal, dir, 3)?;
        // Skip destruction and withhold the returned report from the client.
        process::exit(87);
    }
    check_store(&journal, dir, 3)?;
    ack(&[1, 2])?;
    flush(&journal, &queue, 1, 0)?;
    snapshot(&journal, 3)?;
    check_store(&journal, dir, 4)?;
    ack(&[3])
}

fn launch(dir: &Path, op: &str) -> Result<i32> {
    fs::File::create_new(dir.join(MARKER))?.write_all(op.as_bytes())?;
    #[cfg(target_os = "linux")]
    let exe = Path::new("/proc/self/exe");
    #[cfg(not(target_os = "linux"))]
    let exe = env::current_exe()?;
    let mut child = Command::new(exe)
        .current_dir(dir)
        .env(OP, op)
        .args([
            "--exact",
            "lost_acknowledgement_preserves_atomic_prefix",
            "--nocapture",
        ])
        .stdout(Stdio::null())
        .spawn()?;
    // Host time only bounds a hung child. The worker chooses exact cuts.
    for _ in 0..1500 {
        if let Some(status) = child.try_wait()? {
            compare(dir.join(MARKER).try_exists()?, false)?;
            return status
                .code()
                .ok_or_else(|| format!("{op} terminated by signal").into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let killed = child.kill();
    child.wait()?;
    killed?;
    Err(format!("worker timeout at {op}").into())
}

#[derive(Debug, PartialEq, Eq)]
struct Observation {
    rows: Vec<Vec<u8>>,
    client: Vec<u8>,
    code: i32,
}

fn schedule(dir: &Path) -> Result<Vec<Observation>> {
    fs::File::create_new(dir.join("acks"))?;
    let mut results = fs::File::create_new(dir.join("results.txt"))?;
    let mut transcript = Vec::new();
    for (op, expected, count, end) in [
        ("before", 86, 0, 0),
        ("lose", 87, 3, 1),
        ("conflict", 0, 3, 1),
        ("retry", 0, 4, 4),
        ("verify", 0, 4, 4),
    ] {
        let code = launch(dir, op)?;
        compare(code, expected).map_err(|e| format!("{op} {e}"))?;
        let client = fs::read(dir.join("acks"))?;
        compare(&client, &(0u8..end).collect::<Vec<_>>())?;
        let journal = FjallJournal::open(dir.join("journal"), None)?;
        let rows = check_store(&journal, dir, count).map_err(|e| format!("{op} {e}"))?;
        drop(journal);
        fs::write(
            dir.join(format!("{op}-rows.bin")),
            postcard::to_allocvec(&rows)?,
        )?;
        writeln!(results, "PASS {op} worker={code} client={client:?}")?;
        transcript.push(Observation { rows, client, code });
    }
    drop(results);
    oracle::check_case(dir)?;
    Ok(transcript)
}

#[test]
fn lost_acknowledgement_preserves_atomic_prefix() -> Result {
    if let Some(op) = env::var_os(OP) {
        return worker(op.to_str().ok_or("invalid operation")?);
    }
    let first = tempfile::tempdir()?;
    let second = tempfile::tempdir()?;
    compare(schedule(first.path())?, schedule(second.path())?)?;
    first.close()?;
    second.close()?;
    Ok(())
}
