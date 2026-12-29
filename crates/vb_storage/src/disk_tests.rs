//! Every path that promises to outlive a power loss, one by one: a row without a promise
//! goes in front of it, and after it the journal file has nothing left to lose.

use crate::journal::FjallJournal;
use crate::{EventSeq, JournalEvent, JournalWriterQueue, RunHeaderRecord, StorageLimits};
use vb_core::{RunId, StepIdx, WorkflowDigest, WorkflowId};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

const RUN: RunId = RunId::new(41);

fn row(run: RunId, seq: u64) -> JournalEvent {
    JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::ZERO,
        attempt: 1,
    }
}

fn queue() -> Check<JournalWriterQueue> {
    Ok(JournalWriterQueue::new(8, 4, StorageLimits::DEFAULT)?)
}

fn header() -> RunHeaderRecord {
    RunHeaderRecord {
        run: RUN,
        workflow_id: WorkflowId::new(1),
        compiled_digest: WorkflowDigest::from_bytes([7; 32]),
        status: 0,
        accepted_at_ms: 1,
    }
}

type Path = fn(&mut FjallJournal) -> Check;

/// The strict admission, the strict submission, the strict artifact and the queue with a
/// strict row have models: AdmissionCommit, SubmissionCommit and JournalQueue.
const SYNCED: [(&str, Path); 12] = [
    ("append_strict", |journal| {
        Ok(journal.append_strict(&row(RUN, 0))?)
    }),
    ("append_strict_batch", |journal| {
        Ok(journal.append_strict_batch(&[row(RUN, 0), row(RUN, 1)])?)
    }),
    ("append_strict_batch with one row", |journal| {
        Ok(journal.append_strict_batch(&[row(RUN, 0)])?)
    }),
    ("strict batch", |journal| {
        let mut batch = journal.batch();
        batch.append_event(&row(RUN, 0))?;
        Ok(batch.strict().commit()?)
    }),
    ("empty strict batch", |journal| {
        Ok(journal.batch().strict().commit()?)
    }),
    ("put_run_header", |journal| {
        Ok(journal.put_run_header(&header())?)
    }),
    ("put_snapshot", |journal| {
        let snapshot = crate::recovery::RunSnapshot {
            run: RUN,
            seq: EventSeq::new(1),
            workflow: header().compiled_digest,
            slots: Vec::new(),
            taint: Vec::new(),
        };
        Ok(journal.put_snapshot(&snapshot)?)
    }),
    ("activate_emergency_deny", |journal| {
        journal.activate_emergency_deny()?;
        Ok(())
    }),
    ("flush_batch_durable", |journal| {
        let queue = queue()?;
        queue.enqueue_journaled(row(RUN, 0))?;
        check_assert_eq!(queue.flush_batch_durable(journal)?.written, 1);
        Ok(())
    }),
    ("shutdown_durable", |journal| {
        let queue = queue()?;
        queue.enqueue_journaled(row(RUN, 0))?;
        check_assert_eq!(queue.shutdown_durable(journal)?.written, 1);
        Ok(())
    }),
    ("persist_strict", |journal| Ok(journal.persist_strict()?)),
    ("close", |journal| Ok(journal.close()?)),
];

#[test]
fn every_strict_path_leaves_nothing_without_a_sync() -> Check {
    for (name, write) in SYNCED {
        let dir = tempfile::tempdir()?;
        let mut journal = FjallJournal::open(dir.path(), None)?;
        journal.append_journaled(&row(RunId::new(9), 0))?;
        check_condition!(journal.unsynced_bytes()? > 0, "{name}: the row in front");
        write(&mut journal).map_err(|error| format!("{name}: {error}"))?;
        check_assert_eq!(journal.unsynced_bytes()?, 0, "{name}");
        let end = journal.synced_end();
        let rows = journal.events_for_run(RUN)?;
        drop(journal);
        crate::lose_power(dir.path(), end)?;
        let journal = FjallJournal::open(dir.path(), None)?;
        check_assert_eq!(journal.events_for_run(RUN)?, rows, "{name}");
        check_assert_eq!(journal.events_for_run(RunId::new(9))?.len(), 1, "{name}");
    }
    Ok(())
}

/// The recorder has to be able to say no.
#[test]
fn a_power_loss_takes_the_rows_without_a_sync() -> Check {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    journal.append_strict(&row(RUN, 0))?;
    journal.append_journaled(&row(RUN, 1))?;
    let queue = queue()?;
    queue.enqueue_journaled(row(RUN, 2))?;
    queue.flush_batch(&journal)?;
    check_condition!(journal.unsynced_bytes()? > 0);
    let end = journal.synced_end();
    drop(journal);
    crate::lose_power(dir.path(), end)?;
    let journal = FjallJournal::open(dir.path(), None)?;
    check_assert_eq!(journal.events_for_run(RUN)?, vec![row(RUN, 0)]);
    Ok(())
}
