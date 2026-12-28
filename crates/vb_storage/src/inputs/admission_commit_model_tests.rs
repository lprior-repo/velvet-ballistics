//! `specs/tla/AdmissionCommit.tla`, path by path, on Fjall. A path with a power loss has
//! a database of its own: the loss is a copy whose journal file was cut in the middle of
//! the first batch that is gone. The other paths share one database.

use super::atomic_admission_review_tests::{accepted, receipt, scalar_record};
use super::*;
use crate::{DurabilityProfile, JournalEvent, JournalWriterQueue, StorageLimits};
use std::cell::{Cell, RefCell};
use std::io::Read;
use std::path::Path;
use std::rc::Rc;

#[path = "../../../vb_runtime/src/runtime_tests/tlc_paths.rs"]
mod tlc_paths;
use tlc_paths::{Check, replay};

const FILE: &str = "0.jnl";
const HEAD: u64 = 64 * 1024;

/// Run A with either inputs, and one row of run B.
struct Rows {
    inputs: [RunInputsRecord; 2],
    events: [Vec<JournalEvent>; 2],
    other: JournalEvent,
}

fn rows(run: u64) -> Check<Rows> {
    let inputs = [scalar_record(run, 10)?, scalar_record(run, 20)?];
    let events = |record: &RunInputsRecord| -> Check<Vec<JournalEvent>> {
        Ok(vec![
            accepted(record, 0, record.workflow_digest()),
            receipt(record, 1)?,
        ])
    };
    let [first, second] = &inputs;
    let events = [events(first)?, events(second)?];
    let other = scalar_record(run + 1, 10)?;
    let other = accepted(&other, 0, other.workflow_digest());
    Ok(Rows {
        inputs,
        events,
        other,
    })
}

struct Store {
    rows: Rows,
    journal: Rc<RefCell<FjallJournal>>,
    queue: JournalWriterQueue,
    own: Option<Own>,
}

/// A database that is not shared, and where its journal file ends behind each batch.
struct Own {
    dir: tempfile::TempDir,
    ends: Vec<usize>,
}

fn store(rows: Rows, journal: Rc<RefCell<FjallJournal>>) -> Check<Store> {
    Ok(Store {
        rows,
        journal,
        queue: JournalWriterQueue::new(8, 1, StorageLimits::DEFAULT)?,
        own: None,
    })
}

fn open(rows: Rows, dir: tempfile::TempDir) -> Check<Store> {
    let journal = Rc::new(RefCell::new(FjallJournal::open(dir.path(), None)?));
    journal
        .borrow()
        .database
        .persist(fjall::PersistMode::Buffer)?;
    let ends = vec![written(dir.path())?.len()];
    Ok(Store {
        own: Some(Own { dir, ends }),
        ..store(rows, journal)?
    })
}

/// Fjall fills many megabytes with zeros in advance. The last batch ends in a letter.
fn written(dir: &Path) -> Check<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(dir.join(FILE))?
        .take(HEAD)
        .read_to_end(&mut bytes)?;
    let last = bytes.iter().rposition(|byte| *byte != 0);
    bytes.truncate(last.map_or(0, |at| at + 1));
    assert!(u64::try_from(bytes.len())? < HEAD, "the file is too long");
    Ok(bytes)
}

/// Everything but the journal file.
fn copy(from: &Path, to: &Path) -> Check {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            std::fs::create_dir(&target)?;
            copy(&entry.path(), &target)?;
        } else if entry.file_name() != FILE {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn lose(store: Store, batches: usize) -> Check<Store> {
    let own = store.own.ok_or("a power loss needs its own database")?;
    let Own { dir, mut ends } = own;
    let after = tempfile::tempdir()?;
    copy(dir.path(), after.path())?;
    let mut file = written(dir.path())?;
    drop(store.journal);
    let lost = ends.split_off(ends.len() - batches);
    let end = *ends.last().ok_or("no start")?;
    file.truncate(lost.first().map_or(end, |next| end + (next - end) / 2));
    std::fs::write(after.path().join(FILE), file)?;
    let mut store = open(store.rows, after)?;
    if let Some(own) = &mut store.own {
        own.ends = ends;
    }
    Ok(store)
}

fn reply(result: Result<(), JournalError>) -> Check<&'static str> {
    match result {
        Ok(()) => Ok("Ok"),
        Err(JournalError::DuplicateEvent { .. }) => Ok("Duplicate"),
        Err(JournalError::PayloadDigestMismatch) => Ok("Mismatch"),
        Err(JournalError::Fjall(_) | JournalError::StrictDurabilityFailed) => Ok("Failed"),
        Err(error) => Err(error.into()),
    }
}

fn direct(store: &Store, profile: DurabilityProfile) -> Result<(), JournalError> {
    let Rows { inputs, events, .. } = &store.rows;
    store
        .journal
        .borrow()
        .append_runtime_admission_batch(&events[0], &inputs[0], profile)
}

fn send(store: &Store, which: usize) -> Result<(), JournalError> {
    let Rows { inputs, events, .. } = &store.rows;
    store
        .queue
        .enqueue_journaled_admission_batch(events[which].clone(), inputs[which].clone())
}

fn flush(store: &Store) -> Result<(), JournalError> {
    let before = store.queue.pending_profile_counts()?.journaled;
    let report = store.queue.flush_batch(&store.journal.borrow())?;
    assert_eq!(report.written, report.drained);
    let after = store.queue.pending_profile_counts()?.journaled;
    assert_eq!(after + report.drained, before);
    Ok(())
}

fn serve(store: &Store, op: &str) -> Result<(), JournalError> {
    let op = op.strip_prefix("refuse-").map_or(op, |refused| {
        let journal = store.journal.borrow();
        match refused {
            "close" => journal.fail_next_persist_for_test(),
            _ => journal.fail_next_batch_commit_for_test(),
        }
        refused
    });
    match op {
        "plain1" => direct(store, DurabilityProfile::Journaled),
        "strict1" => direct(store, DurabilityProfile::Strict),
        "queue1" => send(store, 0),
        "queue2" => send(store, 1),
        "now" => store.journal.borrow().append_journaled(&store.rows.other),
        "sync" => store.journal.borrow().append_strict(&store.rows.other),
        "close" => store.journal.borrow_mut().close(),
        "row" => store.queue.enqueue_journaled(store.rows.other.clone()),
        _ => flush(store),
    }
}

/// `inputs, rows of run A, rows of run B|groups that wait`
fn seen(store: &Store) -> Check<String> {
    let Rows {
        inputs,
        events,
        other,
    } = &store.rows;
    let stored = store.journal.borrow().run_inputs(inputs[0].run())?;
    let kept = match &stored {
        None => 0,
        Some(record) => 1 + inputs.iter().position(|it| it == record).ok_or("inputs")?,
    };
    let own = store
        .journal
        .borrow()
        .events_for_run_full(inputs[0].run())?;
    assert_eq!(own, kept.checked_sub(1).map_or(&[][..], |at| &events[at]));
    let others = store.journal.borrow().events_for_run_full(other.run_id())?;
    assert!(others.iter().all(|row| row == other));
    let waiting = store.queue.pending_profile_counts()?.journaled;
    Ok(format!(
        "{kept}{}{}|{}",
        own.len(),
        others.len(),
        waiting.div_ceil(2)
    ))
}

fn step(mut store: Store, op: &str) -> Check<(Store, String)> {
    let reply = match op.strip_prefix("lose") {
        Some(batches) => {
            store = lose(store, batches.parse()?)?;
            "-"
        }
        None => reply(serve(&store, op))?,
    };
    if let Some(own) = &mut store.own {
        store
            .journal
            .borrow()
            .database
            .persist(fjall::PersistMode::Buffer)?;
        let end = written(own.dir.path())?.len();
        if own.ends.last().is_some_and(|last| *last < end) {
            own.ends.push(end);
        }
    }
    let seen = seen(&store)?;
    Ok((store, format!("{reply}|{seen}")))
}

#[test]
fn admission_commit_replays_every_tlc_path() -> Check {
    let all = include_str!("../../tests/fixtures/admission_commit.txt");
    let loses = |path: &str| path.split(',').any(|op| op.starts_with("lose"));
    let losses: Vec<&str> = all.lines().filter(|row| loses(row)).collect();
    let (mut own, mut shared) = (String::new(), String::new());
    for row in all.lines() {
        let (path, _) = row.split_once('|').ok_or("row without observation")?;
        if losses.iter().any(|loss| loss.starts_with(path)) {
            own.extend([row, "\n"]);
        }
        if !loses(path) {
            shared.extend([row, "\n"]);
        }
    }
    let lost = replay(&own, || open(rows(1)?, tempfile::tempdir()?), step)?;
    let dir = tempfile::tempdir()?;
    let journal = Rc::new(RefCell::new(FjallJournal::open(dir.path(), None)?));
    let run = Cell::new(1);
    let start = || store(rows(run.replace(run.get() + 2))?, journal.clone());
    assert_eq!((lost, replay(&shared, start, step)?), (123, 1496));
    Ok(())
}
