//! A history has no hole and never outgrows what one start reads, whichever writer adds to it.
use crate::constants::MAX_RUN_EVENTS;
use crate::test_checks::compare;
use crate::{
    EventSeq, FjallJournal, JournalError, JournalEvent, JournalWriterQueue, StorageLimits,
};
use vb_core::{RunId, StepIdx};

type TestResult = Result<(), Box<dyn std::error::Error>>;
type Writer = fn(&FjallJournal, &JournalEvent) -> Result<(), JournalError>;

const WRITERS: [(&str, Writer); 6] = [
    ("journaled", FjallJournal::append_journaled),
    ("strict", FjallJournal::append_strict),
    ("strict batch", |journal, event| {
        journal.append_strict_batch(std::slice::from_ref(event))
    }),
    ("open batch", |journal, event| {
        let mut batch = journal.batch();
        batch.append_event(event)?;
        batch.commit()
    }),
    ("queue", |journal, event| {
        let queue = JournalWriterQueue::new(4, 4, StorageLimits::DEFAULT)?;
        queue.enqueue_journaled(event.clone())?;
        queue.flush_batch(journal).map(|_| ())
    }),
    ("durable queue", |journal, event| {
        let queue = JournalWriterQueue::new(4, 4, StorageLimits::DEFAULT)?;
        queue.enqueue_journaled(event.clone())?;
        queue.flush_batch_durable(journal).map(|_| ())
    }),
];

fn row(run: u64, seq: u64) -> JournalEvent {
    JournalEvent::StepStarted {
        run: RunId::new(run),
        seq: EventSeq::new(seq),
        step: StepIdx::ZERO,
        attempt: 1,
    }
}

fn seqs(journal: &FjallJournal, run: u64) -> Result<Vec<u64>, JournalError> {
    let events = journal.events_for_run_full(RunId::new(run))?;
    Ok(events.iter().map(|event| event.seq().get()).collect())
}

/// Every order of three rows. Only the row behind the last one is taken.
#[test]
fn every_writer_refuses_a_hole() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    for (writer, (name, append)) in (1_u64..).zip(WRITERS) {
        for (order, wanted) in (0_u64..).zip([[0, 2, 1], [1, 0, 2], [2, 1, 0], [0, 1, 2]]) {
            let run = writer * 10 + order;
            let mut held = 0;
            for seq in wanted {
                let result = append(&journal, &row(run, seq));
                if seq == held {
                    result.map_err(|error| format!("{name}: row {seq} of {wanted:?}: {error}"))?;
                    held += 1;
                } else if !matches!(result, Err(JournalError::SequenceGap { expected, actual })
                    if expected.get() == held && actual.get() == seq)
                {
                    return Err(format!("{name}: row {seq} of {wanted:?}: {result:?}").into());
                }
                compare(seqs(&journal, run)?, (0..held).collect::<Vec<_>>())?;
            }
        }
    }
    Ok(())
}

/// The rows of one batch count for each other, in whatever order they were staged.
#[test]
fn a_batch_is_taken_whole_or_not_at_all() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    for (run, staged, taken) in [
        (1, [0, 1, 2], true),
        (2, [2, 0, 1], true),
        (3, [0, 1, 3], false),
        (4, [1, 2, 3], false),
    ] {
        let mut batch = journal.batch();
        for seq in staged {
            batch.append_event(&row(run, seq))?;
        }
        compare(batch.commit().is_ok(), taken)?;
        compare(seqs(&journal, run)?.len(), if taken { 3 } else { 0 })?;
    }
    Ok(())
}

#[test]
fn every_writer_refuses_the_row_that_no_start_could_read() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    for (run, (name, append)) in (1_u64..).zip(WRITERS) {
        journal.insert_event_unchecked(&row(run, 0))?;
        journal.insert_event_unchecked(&row(run, MAX_RUN_EVENTS - 2))?;
        append(&journal, &row(run, MAX_RUN_EVENTS - 1))
            .map_err(|error| format!("{name}: the last row: {error}"))?;
        let result = append(&journal, &row(run, MAX_RUN_EVENTS));
        if !matches!(result, Err(JournalError::TooManyEvents { run: refused, .. }) if refused.get() == run)
        {
            return Err(format!("{name}: one row too many: {result:?}").into());
        }
    }
    Ok(())
}

/// The limit of specs/tla/JournalHistory.cfg.
const MODEL_LIMIT: u64 = 6;

/// A run that holds the rows `0..held` of the model, `shift` rows further on. A shifted
/// history keeps its first row, so that all rows below count.
fn seed(journal: &FjallJournal, run: u64, shift: u64, held: u64) -> TestResult {
    if let Some(previous) = shift.checked_sub(1) {
        journal.insert_event_unchecked(&row(run, 0))?;
        journal.insert_event_unchecked(&row(run, previous))?;
    }
    for seq in 0..held {
        let shifted = shift.checked_add(seq).ok_or("seed sequence overflow")?;
        journal.insert_event_unchecked(&row(run, shifted))?;
    }
    Ok(())
}

fn verdict(result: &Result<(), JournalError>) -> &'static str {
    match result {
        Ok(()) => "Taken",
        Err(JournalError::DuplicateEvent { .. }) => "Duplicate",
        Err(JournalError::SequenceGap { .. }) => "Gap",
        Err(JournalError::TooManyEvents { .. }) => "Full",
        Err(_) => "Other",
    }
}

/// Every offer of the model through every writer, at the end of the longest history that
/// a start reads.
#[test]
fn every_writer_agrees_with_every_tlc_offer() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let fixture = include_str!("../../tests/fixtures/journal_history.txt");
    let (mut run, mut offers) = (0_u64, 0_usize);
    for line in fixture.lines().filter(|line| line.starts_with("Offer|")) {
        let fields: Vec<&str> = line.split('|').collect();
        let [_, held, seq, wanted] = fields.as_slice() else {
            return Err(format!("malformed row: {line}").into());
        };
        let (held, seq) = (held.parse::<u64>()?, seq.parse::<u64>()?);
        for (name, append) in WRITERS {
            run += 1;
            let shift = MAX_RUN_EVENTS - MODEL_LIMIT;
            seed(&journal, run, shift, held)?;
            // The queue takes a row that is there already when it is the same row.
            let mut offer = row(run, shift + seq);
            if let JournalEvent::StepStarted { attempt, .. } = &mut offer {
                *attempt = 2;
            }
            let result = append(&journal, &offer);
            if verdict(&result) != *wanted {
                return Err(format!("{name}: {line}: {result:?}").into());
            }
        }
        offers += 1;
    }
    compare(offers, 56)?;
    Ok(())
}
