#![forbid(unsafe_code)]
//! Replay TerminalCheckpointBatch against strict journal batches and a fresh
//! disk open. No cleanup API is called by the test.
use vb_core::{RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_storage::{EventSeq, FjallJournal, JournalError, JournalEvent as Event, JournalWriteBatch};

type Case<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(72);
const PEER: RunId = RunId::new(73);
const ROWS: &str = include_str!("fixtures/terminal_checkpoint_batch.txt");

fn accepted() -> Event {
    Event::RunAccepted {
        run: RUN,
        seq: EventSeq::ZERO,
        workflow: WorkflowDigest::from_bytes([1; 32]),
    }
}

fn prefix() -> [Event; 2] {
    [
        accepted(),
        Event::StepStarted {
            run: RUN,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 1,
        },
    ]
}

fn seed(db: &FjallJournal) -> Case {
    for event in prefix() {
        db.append_strict(&event)?;
    }
    db.put_checkpoint(RUN, EventSeq::ZERO, b"first")?;
    db.put_checkpoint(RUN, EventSeq::new(1), b"last")?;
    db.put_checkpoint(PEER, EventSeq::new(1), b"peer")?;
    Ok(())
}

fn resolve(mut batch: JournalWriteBatch<'_>, cut: &str) -> Case {
    match cut {
        "Commit" => batch.commit()?,
        "Drop" => drop(batch),
        "Reject" => {
            let rejected = batch.append_event(&accepted());
            if !matches!(rejected, Err(JournalError::DuplicateEvent { run, seq })
                if run == RUN && seq == EventSeq::ZERO)
            {
                return Err(format!("wrong append result: {rejected:?}").into());
            }
            let commit = batch.commit();
            if !matches!(commit, Err(JournalError::BatchAborted)) {
                return Err(format!("wrong poisoned commit result: {commit:?}").into());
            }
        }
        _ => return Err(format!("unknown cut: {cut}").into()),
    }
    Ok(())
}

fn retained(db: &FjallJournal) -> Case<bool> {
    let rows = db.checkpoints(RUN)?;
    if rows.is_empty() {
        return Ok(false);
    }
    let expected = [
        (EventSeq::ZERO, b"first".to_vec()),
        (EventSeq::new(1), b"last".to_vec()),
    ];
    if rows != expected {
        return Err(format!("changed checkpoint bytes or partial deletion: {rows:?}").into());
    }
    Ok(true)
}

fn observe(db: &FjallJournal, event: &Event, phase: &str) -> Case<String> {
    let events = db.events_for_run_full(RUN)?;
    let Some(tail) = events.strip_prefix(&prefix()) else {
        return Err(format!("damaged prefix: {events:?}").into());
    };
    let appended = match tail {
        [] => false,
        [row] if row == event => true,
        _ => return Err(format!("unexpected tail: {tail:?}").into()),
    };
    let peer = db.checkpoints(PEER)? == [(EventSeq::new(1), b"peer".to_vec())];
    Ok(format!(
        "{phase}|{}|{}|{}",
        u8::from(appended),
        u8::from(retained(db)?),
        u8::from(peer)
    ))
}

fn replay(event: &Event, cut: &str) -> Case<[String; 3]> {
    let dir = tempfile::tempdir()?;
    let db = FjallJournal::open(dir.path(), None)?;
    seed(&db)?;
    let mut batch = JournalWriteBatch::new(&db).strict();
    batch.append_event(event)?;
    let staged = observe(&db, event, "Staged")?;
    resolve(batch, cut)?;
    let resolved = observe(&db, event, "Resolved")?;
    drop(db);
    let reopened = FjallJournal::open(dir.path(), None)?;
    Ok([staged, resolved, observe(&reopened, event, "Reopened")?])
}

fn candidate(name: &str) -> Case<Event> {
    let run = RUN;
    let seq = EventSeq::new(2);
    let attempt = 1;
    Ok(match name {
        "Finish" => Event::RunFinished {
            run,
            seq,
            attempt,
            result: SlotIdx::ZERO,
        },
        "Fail" => Event::RunFailedEvent { run, seq, attempt },
        "Cancel" => Event::RunCancelled {
            run,
            seq,
            attempt,
            reason: None,
        },
        "Kill" => Event::RunKilled { run, seq, attempt },
        "Wait" => Event::WaitScheduledEvent {
            run,
            seq,
            attempt,
            step: StepIdx::ZERO,
        },
        _ => return Err(format!("unknown event: {name}").into()),
    })
}

#[test]
fn terminal_checkpoint_batch_replays_tlc_cuts() -> Case {
    let mut rows = Vec::new();
    for name in ["Finish", "Fail", "Cancel", "Kill", "Wait"] {
        let event = candidate(name)?;
        for cut in ["Commit", "Drop", "Reject"] {
            for observation in replay(&event, cut)? {
                rows.push(format!("{name}|{cut}|{observation}"));
            }
        }
    }
    rows.sort_unstable();
    if rows.iter().map(String::as_str).ne(ROWS.lines()) {
        return Err(format!("terminal checkpoint replay differs from TLC: {rows:?}").into());
    }
    Ok(())
}

#[test]
fn peer_terminal_cleanup_cannot_escape_a_refused_batch() -> Case {
    let dir = tempfile::tempdir()?;
    let open = || FjallJournal::open(dir.path(), None);
    let db = open()?;
    seed(&db)?;
    let peer_prefix = [
        Event::RunAccepted {
            run: PEER,
            seq: EventSeq::ZERO,
            workflow: WorkflowDigest::from_bytes([2; 32]),
        },
        Event::StepStarted {
            run: PEER,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 1,
        },
    ];
    db.append_strict_batch(&peer_prefix)?;
    db.put_checkpoint(PEER, EventSeq::ZERO, b"peer-first")?;
    let peer_images = [
        (EventSeq::ZERO, b"peer-first".to_vec()),
        (EventSeq::new(1), b"peer".to_vec()),
    ];
    let peer_finish = Event::RunFinished {
        run: PEER,
        seq: EventSeq::new(2),
        attempt: 1,
        result: SlotIdx::ZERO,
    };
    let unchanged = |db: &FjallJournal| -> Case {
        if db.checkpoints(PEER)? != peer_images || db.events_for_run_full(PEER)? != peer_prefix {
            return Err("peer terminal or checkpoint deletion escaped its batch".into());
        }
        Ok(())
    };
    drop(db);
    let db = open()?;
    unchanged(&db)?;
    let mut batch = JournalWriteBatch::new(&db).strict();
    batch.append_event(&peer_finish)?;
    unchanged(&db)?;
    // A duplicate belonging to RUN poisons the independent peer's terminal write.
    resolve(batch, "Reject")?;
    unchanged(&db)?;
    drop(db);
    let db = open()?;
    unchanged(&db)?;
    if !retained(&db)? || db.events_for_run_full(RUN)? != prefix() {
        return Err("refusal changed the original run".into());
    }
    // The same terminal must still be admissible and delete only its own images.
    let mut retry = JournalWriteBatch::new(&db).strict();
    retry.append_event(&peer_finish)?;
    retry.commit()?;
    drop(db);
    let db = open()?;
    let mut expected = peer_prefix.to_vec();
    expected.push(peer_finish);
    if !db.checkpoints(PEER)?.is_empty()
        || db.events_for_run_full(PEER)? != expected
        || !retained(&db)?
        || db.events_for_run_full(RUN)? != prefix()
    {
        return Err("peer retry did not commit exactly its own terminal cleanup".into());
    }
    Ok(())
}
