//! `specs/tla/AdmissionCommit.tla`, path by path, on a Fjall database of its own.
//! A power loss is a copy of the database whose journal file was cut in the middle of
//! the first batch that is lost.

use super::atomic_admission_review_tests::{accepted, receipt, scalar_record};
use super::*;
use crate::{DurabilityProfile, EventSeq, JournalEvent, JournalWriterQueue, StorageLimits};
use std::path::Path;

#[path = "../../../vb_runtime/src/runtime_tests/tlc_paths.rs"]
mod tlc_paths;
use tlc_paths::{Check, replay};

const FILE: &str = "0.jnl";

/// Run A with either inputs, and one row of run B.
struct Rows {
    inputs: [RunInputsRecord; 2],
    events: [Vec<JournalEvent>; 2],
    other: JournalEvent,
}

fn rows() -> Check<Rows> {
    let inputs = [scalar_record(1, 10)?, scalar_record(1, 20)?];
    let events = |record: &RunInputsRecord| -> Check<Vec<JournalEvent>> {
        Ok(vec![
            accepted(record, 0, record.workflow_digest()),
            receipt(record, 1)?,
        ])
    };
    let [first, second] = &inputs;
    let events = [events(first)?, events(second)?];
    let other = scalar_record(2, 10)?;
    let other = accepted(&other, 0, other.workflow_digest());
    Ok(Rows {
        inputs,
        events,
        other,
    })
}

struct Store<'a> {
    rows: &'a Rows,
    dir: tempfile::TempDir,
    journal: FjallJournal,
    queue: JournalWriterQueue,
    /// Where the journal file ends behind each batch, the empty database first.
    ends: Vec<usize>,
}

/// Fjall fills the file with zeros in advance. The last batch ends in a letter.
fn file_end(dir: &Path) -> Check<usize> {
    let bytes = std::fs::read(dir.join(FILE))?;
    Ok(bytes
        .iter()
        .rposition(|byte| *byte != 0)
        .map_or(0, |at| at + 1))
}

fn open(rows: &Rows, dir: tempfile::TempDir) -> Check<Store<'_>> {
    let journal = FjallJournal::open(dir.path(), None)?;
    journal.database.persist(fjall::PersistMode::Buffer)?;
    let ends = vec![file_end(dir.path())?];
    let queue = JournalWriterQueue::new(8, 1, StorageLimits::DEFAULT)?;
    Ok(Store {
        rows,
        dir,
        journal,
        queue,
        ends,
    })
}

fn copy(from: &Path, to: &Path) -> Check {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            std::fs::create_dir(&target)?;
            copy(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn lose(store: Store<'_>, batches: usize) -> Check<Store<'_>> {
    let Store {
        rows,
        dir,
        journal,
        mut ends,
        ..
    } = store;
    let after = tempfile::tempdir()?;
    copy(dir.path(), after.path())?;
    drop(journal);
    let lost = ends.split_off(ends.len() - batches);
    let end = *ends.last().ok_or("no start")?;
    let cut = lost.first().map_or(end, |next| end + (next - end) / 2);
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(after.path().join(FILE))?;
    file.set_len(u64::try_from(cut)?)?;
    drop(file);
    Ok(Store {
        ends,
        ..open(rows, after)?
    })
}

fn reply(result: Result<(), JournalError>) -> Check<&'static str> {
    match result {
        Ok(()) => Ok("Ok"),
        Err(JournalError::DuplicateEvent { .. }) => Ok("Duplicate"),
        Err(JournalError::PayloadDigestMismatch) => Ok("Mismatch"),
        Err(JournalError::Fjall(_)) => Ok("Failed"),
        Err(error) => Err(error.into()),
    }
}

fn direct(store: &Store<'_>, which: usize, profile: DurabilityProfile) -> Result<(), JournalError> {
    store.journal.append_runtime_admission_batch(
        &store.rows.events[which],
        &store.rows.inputs[which],
        profile,
    )
}

fn send(store: &Store<'_>, which: usize) -> Result<(), JournalError> {
    let Rows { inputs, events, .. } = store.rows;
    store
        .queue
        .enqueue_journaled_admission_batch(events[which].clone(), inputs[which].clone())
}

fn flush(store: &Store<'_>) -> Result<(), JournalError> {
    let before = store.queue.pending_profile_counts()?.journaled;
    let report = store.queue.flush_batch(&store.journal)?;
    assert_eq!(report.written, report.drained);
    let after = store.queue.pending_profile_counts()?.journaled;
    assert_eq!(after + report.drained, before);
    Ok(())
}

fn serve(store: &Store<'_>, op: &str) -> Result<(), JournalError> {
    let op = op.strip_prefix("refuse-").map_or(op, |refused| {
        store.journal.fail_next_batch_commit_for_test();
        refused
    });
    match op {
        "plain1" => direct(store, 0, DurabilityProfile::Journaled),
        "strict1" => direct(store, 0, DurabilityProfile::Strict),
        "queue1" => send(store, 0),
        "queue2" => send(store, 1),
        "row" => store.queue.enqueue_journaled(store.rows.other.clone()),
        _ => flush(store),
    }
}

/// `inputs, rows of run A, rows of run B|groups that wait`
fn seen(store: &Store<'_>) -> Check<String> {
    let Rows {
        inputs,
        events,
        other,
    } = store.rows;
    let stored = store.journal.run_inputs(RunId::new(1))?;
    let kept = match &stored {
        None => 0,
        Some(record) => 1 + inputs.iter().position(|it| it == record).ok_or("inputs")?,
    };
    let own = store.journal.events_for_run_full(RunId::new(1))?;
    assert_eq!(own, kept.checked_sub(1).map_or(&[][..], |at| &events[at]));
    let others = store.journal.events_for_run_full(RunId::new(2))?;
    assert!(others.iter().all(|row| row == other));
    let waiting = store.queue.pending_profile_counts()?.journaled;
    Ok(format!(
        "{kept}{}{}|{}",
        own.len(),
        others.len(),
        waiting.div_ceil(2)
    ))
}

fn step<'a>(mut store: Store<'a>, op: &str) -> Check<(Store<'a>, String)> {
    let reply = match op.strip_prefix("lose") {
        Some(batches) => {
            store = lose(store, batches.parse()?)?;
            "-"
        }
        None => reply(serve(&store, op))?,
    };
    store.journal.database.persist(fjall::PersistMode::Buffer)?;
    let end = file_end(store.dir.path())?;
    if store.ends.last().is_some_and(|last| *last < end) {
        store.ends.push(end);
    }
    let seen = seen(&store)?;
    Ok((store, format!("{reply}|{seen}")))
}

#[test]
fn admission_commit_replays_every_tlc_path() -> Check {
    let rows = rows()?;
    let paths = include_str!("../../tests/fixtures/admission_commit.txt");
    let start = || open(&rows, tempfile::tempdir()?);
    assert_eq!(replay(paths, start, step)?, 621);
    Ok(())
}
