//! `specs/tla/JournalQueue.tla`, path by path, on the production queue and Fjall.

use super::*;
use crate::EventSeq;
use std::sync::atomic::Ordering;
use vb_core::{RunId, StepIdx};

#[path = "../../../../vb_runtime/src/runtime_tests/tlc_paths.rs"]
mod tlc_paths;
use tlc_paths::{Check, replay};

/// A queue of its own on a journal that all paths share, with one run for each path.
struct Store<'a> {
    queue: JournalWriterQueue,
    journal: &'a FjallJournal,
    run: RunId,
    accepted: u64,
}

fn store(journal: &FjallJournal, run: u64) -> Check<Store<'_>> {
    // What the paths before this one left behind is none of this one's rows.
    journal.persist_strict()?;
    Ok(Store {
        queue: JournalWriterQueue::new(4, 2, StorageLimits::DEFAULT)?,
        journal,
        run: RunId::new(run),
        accepted: 0,
    })
}

fn row(run: RunId, seq: u64) -> JournalEvent {
    JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::ZERO,
        attempt: 1,
    }
}

fn send(store: &mut Store<'_>, op: &str) -> Check<&'static str> {
    let rows = match op {
        "put" | "sure" => 1,
        "pair" => 2,
        _ => 3,
    };
    let end = store
        .accepted
        .checked_add(rows)
        .ok_or("sequence overflow")?;
    let result = match op {
        "put" => store
            .queue
            .enqueue_journaled(row(store.run, store.accepted)),
        "sure" => store.queue.enqueue_strict(row(store.run, store.accepted)),
        _ => {
            let group = (store.accepted..end).map(|seq| row(store.run, seq));
            store.queue.enqueue_journaled_batch(group.collect())
        }
    };
    match result {
        Ok(()) => {
            store.accepted = end;
            Ok("Queued")
        }
        Err(JournalError::QueueFull) => Ok("Full"),
        Err(JournalError::QueueShutdown) => Ok("Shutdown"),
        Err(error) => Err(error.into()),
    }
}

fn serve(store: &Store<'_>, op: &str) -> Check<&'static str> {
    let refuse = op.starts_with("refuse");
    store
        .journal
        .fail_next_batch_commit
        .store(refuse, Ordering::SeqCst);
    let result = match op {
        "stop" | "refuse-stop" => store.queue.shutdown_durable(store.journal),
        "stop-unsynced" => store.queue.shutdown(store.journal),
        "flush-durable" => store.queue.flush_batch_durable(store.journal),
        _ => store.queue.flush_batch(store.journal),
    };
    match result {
        Ok(report) => {
            check_assert_eq!(report.written, report.drained);
            Ok(if op.starts_with("flush") {
                "Wrote"
            } else {
                "Stopped"
            })
        }
        Err(JournalError::Fjall(_)) if refuse => Ok("Failed"),
        Err(error) => Err(error.into()),
    }
}

fn step<'a>(mut store: Store<'a>, op: &str) -> Check<(Store<'a>, String)> {
    let reply = match op {
        "put" | "sure" | "pair" | "triple" => send(&mut store, op)?,
        _ => serve(&store, op)?,
    };
    let counts = store.queue.pending_profile_counts()?;
    let pending = counts
        .journaled
        .checked_add(counts.strict)
        .ok_or("pending count overflow")?;
    let last = if pending == 0 {
        None
    } else {
        let seq = store
            .accepted
            .checked_sub(1)
            .ok_or("pending rows without acceptance")?;
        Some(EventSeq::new(seq))
    };
    check_assert_eq!(store.queue.pending_high_water_for_run(store.run)?, last);
    let disk = store.journal.events_for_run(store.run)?;
    check_condition!(
        disk.iter()
            .zip(0..)
            .all(|(found, seq)| *found == row(store.run, seq))
    );
    let gate = match store.queue.probe_accepting_writes() {
        Ok(()) => "open",
        Err(JournalError::QueueFull) => "full",
        Err(JournalError::QueueShutdown) => "closed",
        Err(error) => return Err(error.into()),
    };
    let room = store.queue.free_event_room()?;
    let safe = match store.journal.unsynced_bytes()? {
        0 => "synced",
        _ => "loose",
    };
    let seen = format!("{reply}|{pending}|{}|{gate}|{room}|{safe}", disk.len());
    Ok((store, seen))
}

#[test]
fn journal_queue_replays_every_tlc_path() -> Check {
    let rows = include_str!("../../../tests/fixtures/journal_queue.txt");
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let paths = std::cell::Cell::new(0_u64);
    let start = || {
        paths.set(paths.get().checked_add(1).ok_or("path count overflow")?);
        store(&journal, paths.get())
    };
    check_assert_eq!(replay(rows, start, step)?, 4603);
    Ok(())
}
