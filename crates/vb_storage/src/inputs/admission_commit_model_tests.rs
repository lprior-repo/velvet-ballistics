//! `specs/tla/AdmissionCommit.tla`, path by path, on Fjall. A path with a power loss has
//! a database of its own: the loss is a copy whose journal file was cut in the middle of
//! the first batch that is gone. The other paths share one database.

use super::atomic_admission_review_tests::{accepted, receipt, scalar_record};
use super::power_loss::{Ends, Own};
use super::*;
use crate::test_checks::{compare, require};
use crate::{DurabilityProfile, JournalEvent, JournalWriterQueue, StorageLimits};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[path = "../../../vb_runtime/src/runtime_tests/tlc_paths.rs"]
mod tlc_paths;
use tlc_paths::{Check, replay};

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
    let other = scalar_record(run.checked_add(1).ok_or("other run overflow")?, 10)?;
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
    ends: Ends,
    own: Option<Own>,
}

fn store(rows: Rows, journal: Rc<RefCell<FjallJournal>>) -> Check<Store> {
    // What the paths before this one left behind is none of this one's rows.
    journal.borrow().persist_strict()?;
    let ends = Ends::new(&journal.borrow())?;
    Ok(Store {
        rows,
        journal,
        ends,
        queue: JournalWriterQueue::new(8, 1, StorageLimits::DEFAULT)?,
        own: None,
    })
}

fn open(rows: Rows, dir: tempfile::TempDir) -> Check<Store> {
    let journal = Rc::new(RefCell::new(FjallJournal::open(dir.path(), None)?));
    Ok(Store {
        own: Some(Own::new(dir)),
        ..store(rows, journal)?
    })
}

fn lose(store: Store, batches: usize) -> Check<Store> {
    let own = store.own.ok_or("a power loss needs its own database")?;
    let (own, journal, ends) = own.lose(&store.journal.borrow(), &store.ends, batches)?;
    Ok(Store {
        journal: Rc::new(RefCell::new(journal)),
        queue: JournalWriterQueue::new(8, 1, StorageLimits::DEFAULT)?,
        ends,
        own: Some(own),
        rows: store.rows,
    })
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

fn flush(store: &Store) -> Check<&'static str> {
    let before = store.queue.pending_profile_counts()?.journaled;
    let report = match store.queue.flush_batch(&store.journal.borrow()) {
        Ok(report) => report,
        Err(error) => return reply(Err(error)),
    };
    compare(report.written, report.drained)?;
    let after = store.queue.pending_profile_counts()?.journaled;
    compare(after.checked_add(report.drained), Some(before))?;
    Ok("Ok")
}

fn serve(store: &Store, op: &str) -> Check<&'static str> {
    let op = op.strip_prefix("refuse-").map_or(op, |refused| {
        let journal = store.journal.borrow();
        match refused {
            "close" => journal.fail_next_persist_for_test(),
            _ => journal.fail_next_batch_commit_for_test(),
        }
        refused
    });
    let Rows { inputs, events, .. } = &store.rows;
    reply(match op {
        "plain1" => direct(store, DurabilityProfile::Journaled),
        "strict1" => direct(store, DurabilityProfile::Strict),
        "queue1" => store
            .queue
            .enqueue_journaled_admission_batch(events[0].clone(), inputs[0].clone()),
        "queue2" => store
            .queue
            .enqueue_journaled_admission_batch(events[1].clone(), inputs[1].clone()),
        "now" => store.journal.borrow().append_journaled(&store.rows.other),
        "sync" => store.journal.borrow().append_strict(&store.rows.other),
        "close" => store.journal.borrow_mut().close(),
        "row" => store.queue.enqueue_journaled(store.rows.other.clone()),
        _ => return flush(store),
    })
}

/// `inputs, rows of run A, rows of run B|groups that wait|batches without a sync`
fn seen(store: &Store) -> Check<String> {
    let Rows {
        inputs,
        events,
        other,
    } = &store.rows;
    let stored = store.journal.borrow().run_inputs(inputs[0].run())?;
    let (kept, expected) = match &stored {
        None => (0, &[][..]),
        Some(record) if record == &inputs[0] => (1, events[0].as_slice()),
        Some(record) if record == &inputs[1] => (2, events[1].as_slice()),
        Some(_) => return Err("unexpected retained inputs".into()),
    };
    let own = store
        .journal
        .borrow()
        .events_for_run_full(inputs[0].run())?;
    compare(own.as_slice(), expected)?;
    let others = store.journal.borrow().events_for_run_full(other.run_id())?;
    require(
        others.iter().all(|row| row == other),
        "unexpected other run row",
    )?;
    let waiting = store.queue.pending_profile_counts()?.journaled;
    Ok(format!(
        "{kept}{}{}|{}|{}",
        own.len(),
        others.len(),
        waiting.div_ceil(2),
        store.ends.unsynced(&store.journal.borrow())
    ))
}

fn step(mut store: Store, op: &str) -> Check<(Store, String)> {
    let reply = match op.strip_prefix("lose") {
        Some(batches) => {
            store = lose(store, batches.parse()?)?;
            "-"
        }
        None => serve(&store, op)?,
    };
    store.ends.note(&store.journal.borrow())?;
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
    let run = Cell::new(1_u64);
    let start = || {
        let next = run.get().checked_add(2).ok_or("shared run overflow")?;
        store(rows(run.replace(next))?, journal.clone())
    };
    compare((lost, replay(&shared, start, step)?), (123, 1496))?;
    Ok(())
}
