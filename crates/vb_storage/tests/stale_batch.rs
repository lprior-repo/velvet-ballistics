//! Pause a public batch between staging and commit. Another writer claims
//! one or more keys without relying on thread scheduling or timing.
#![forbid(unsafe_code)]

use vb_core::{ActionId, RunId, StepIdx};
use vb_storage::{
    EventSeq, FjallJournal, JournalError, JournalEvent, JournalWriterQueue, StorageLimits,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const FIRST: RunId = RunId::new(42);
const SECOND: RunId = RunId::new(43);

fn event(run: RunId, seq: u64, attempt: u16) -> JournalEvent {
    JournalEvent::ActionFailedEvent {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(1),
        action: ActionId::new(1),
        attempt,
    }
}

#[derive(Clone, Copy, Debug)]
enum Winner {
    Direct,
    Batch,
    Queue,
}

impl Winner {
    fn publish(self, journal: &FjallJournal, events: &[JournalEvent]) -> TestResult {
        match self {
            Self::Direct => {
                for row in events {
                    journal.append_strict(row)?;
                }
            }
            Self::Batch => {
                let mut batch = journal.batch();
                for row in events {
                    batch.append_event(row)?;
                }
                batch.strict().commit()?;
            }
            Self::Queue => {
                let queue =
                    JournalWriterQueue::new(events.len(), events.len(), StorageLimits::DEFAULT)?;
                queue.enqueue_journaled_batch(events.to_vec())?;
                queue.flush_batch_durable(journal)?;
            }
        }
        Ok(())
    }
}

fn assert_winners(first: &[JournalEvent], second: &[JournalEvent], multiple: bool) {
    if multiple {
        assert_eq!(
            first,
            [event(FIRST, 0, 1), event(FIRST, 1, 2), event(FIRST, 2, 2)]
        );
        assert_eq!(second, [event(SECOND, 0, 2)]);
    } else {
        assert_eq!(first, [event(FIRST, 0, 1), event(FIRST, 1, 2)]);
        assert_eq!(second, []);
    }
}

fn check_journal(journal: &FjallJournal, multiple: bool) -> TestResult {
    assert_winners(
        &journal.events_for_run_full(FIRST)?,
        &journal.events_for_run_full(SECOND)?,
        multiple,
    );
    Ok(())
}

fn interleave(winner: Winner, strict: bool, multiple: bool) -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    journal.append_strict(&event(FIRST, 0, 1))?;

    // Stage conflicts in descending key order. Uncontested writes on both
    // sides of the conflicts must also be absent after the failed commit.
    let mut stale = journal.batch();
    for (run, seq) in [(FIRST, 3), (SECOND, 0), (FIRST, 2), (FIRST, 1), (FIRST, 4)] {
        stale.append_event(&event(run, seq, 1))?;
    }
    let mut claimed = vec![event(FIRST, 1, 2)];
    if multiple {
        claimed.extend([event(FIRST, 2, 2), event(SECOND, 0, 2)]);
    }
    winner.publish(&journal, &claimed)?;
    check_journal(&journal, multiple)?;

    let stale = if strict { stale.strict() } else { stale };
    let result = stale.commit();
    if !matches!(
        result,
        Err(JournalError::DuplicateEvent { run, seq }) if run == FIRST && seq == EventSeq::new(1)
    ) {
        return Err(format!(
            "{winner:?} strict={strict} multiple={multiple}: expected DuplicateEvent at (42, 1), got {result:?}"
        ).into());
    }
    check_journal(&journal, multiple)?;
    drop(journal);
    check_journal(&FjallJournal::open(dir.path(), None)?, multiple)
}

#[test]
fn stale_batch_rejects_lowest_conflict_without_partial_writes() -> TestResult {
    for winner in [Winner::Direct, Winner::Batch, Winner::Queue] {
        for strict in [false, true] {
            for multiple in [false, true] {
                interleave(winner, strict, multiple)?;
            }
        }
    }
    Ok(())
}
