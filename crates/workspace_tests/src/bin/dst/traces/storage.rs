//! Real queue replay. Restart closes and reopens Fjall. Process cuts run in dst_lostack.
use super::{Class, Error, Failure, Invariant, Op, Oracle, Outcome, PREFIX};
use std::path::Path;
use vb_core::{ActionId, RunId, StepIdx};
use vb_storage::{
    EventSeq, FjallJournal, JournalError, JournalEvent, JournalWriterQueue, StorageLimits,
};

pub(super) const HEADER: &str = "storage-v1 runs73+74-groups121 empty";
pub(crate) const STORAGE_EXAMPLE: &[Op] = {
    use Op::*;
    &[
        Submit, Restart, Inspect, Submit, Ack, Inspect, Drop, Restart, Inspect, Submit, Ack, Ack,
        Restart, Inspect,
    ]
};

impl From<JournalError> for Error {
    fn from(_: JournalError) -> Self {
        Self::Storage
    }
}

fn row(run: u64, seq: u64) -> JournalEvent {
    JournalEvent::ActionFailedEvent {
        run: RunId::new(run),
        seq: EventSeq::new(seq),
        step: StepIdx::new(1),
        action: ActionId::new(2),
        attempt: 1,
    }
}

struct Worker {
    db: FjallJournal,
    queue: JournalWriterQueue,
    client: usize,
}

impl Worker {
    fn open(path: &Path, client: usize) -> Result<Self, Error> {
        Ok(Self {
            db: FjallJournal::open(path, None)?,
            queue: JournalWriterQueue::new(4, 1, StorageLimits::DEFAULT)?,
            client,
        })
    }

    fn submit(&self) -> Result<(), Error> {
        // Resend from the last observed reply, independent of database state.
        if self.client == 0 {
            self.queue.enqueue_journaled(row(73, 0))?;
        }
        if self.client <= 1 {
            self.queue
                .enqueue_journaled_batch(vec![row(74, 0), row(73, 1)])?;
        }
        self.queue.enqueue_journaled(row(74, 1))?;
        Ok(())
    }

    fn flush(&mut self, op: Op, expected: usize) -> Result<Option<Failure>, Error> {
        let report = match self.queue.flush_batch_durable(&self.db) {
            Ok(report) => report,
            Err(JournalError::DuplicateEvent { run, seq }) => {
                return Ok(Some(mismatch(
                    op,
                    Invariant::FlushReport,
                    Class::ExactReport,
                    Class::DuplicateRefusal(run.get(), seq.get()),
                )));
            }
            Err(e) => return Err(e.into()),
        };
        if (report.drained, report.written) != (expected, expected) {
            return Ok(Some(mismatch(
                op,
                Invariant::FlushReport,
                Class::ExactReport,
                Class::Diverged,
            )));
        }
        if op == Op::Ack {
            self.client = self.client.checked_add(report.written).ok_or(Error::Size)?;
        }
        Ok(None)
    }

    fn observe(
        &self,
        model: &Oracle,
        steps: usize,
        op: Op,
        report: Option<Failure>,
    ) -> Result<Outcome, Error> {
        // Independent of the queue's selector and its flush report.
        let (a, b) = match model.committed {
            0 => (0, 0),
            1 => (1, 0),
            2 => (2, 1),
            3 => (2, 2),
            _ => return Err(Error::Size),
        };
        let mut durable = 0usize;
        let mut failure = report;
        for (run, length) in [(73, a), (74, b)] {
            let actual = self.db.events_for_run_full(RunId::new(run))?;
            let expected: Vec<_> = (0..length).map(|seq| row(run, seq)).collect();
            durable = durable.checked_add(actual.len()).ok_or(Error::Size)?;
            if actual != expected && failure.is_none() {
                failure = Some(mismatch(
                    op,
                    Invariant::DurableRows,
                    Class::ExactPrefix,
                    Class::Diverged,
                ));
            }
        }
        let ack = *PREFIX.get(model.received).ok_or(Error::Size)?;
        if self.client != ack && failure.is_none() {
            let observed = if self.client < ack {
                Class::Stale
            } else {
                Class::Premature
            };
            failure = Some(mismatch(
                op,
                Invariant::ClientAck,
                Class::Advanced,
                observed,
            ));
        }
        let (pending, high_a, high_b) = match (model.queued, model.lost, model.received) {
            (false, _, _) => (0, None, None),
            (true, false, 0) => (4, Some(1), Some(1)),
            (true, false, 1) => (3, Some(1), Some(1)),
            (true, true, 1) | (true, false, 2) => (1, None, Some(1)),
            _ => return Err(Error::Size),
        };
        let counts = self.queue.pending_profile_counts()?;
        let high = |id| {
            self.queue
                .pending_high_water_for_run(RunId::new(id))
                .map(|v| v.map(|seq| seq.get()))
        };
        if (counts.journaled, counts.strict, high(73)?, high(74)?) != (pending, 0, high_a, high_b)
            && failure.is_none()
        {
            failure = Some(mismatch(
                op,
                Invariant::PendingGroups,
                Class::ExactQueue,
                Class::Diverged,
            ));
        }
        Ok(Outcome {
            failure,
            steps,
            durable,
            acknowledged: self.client,
            pending: counts.journaled,
        })
    }
}

fn mismatch(operation: Op, invariant: Invariant, expected: Class, actual: Class) -> Failure {
    Failure {
        scenario: HEADER,
        operation,
        invariant,
        expected,
        actual,
    }
}

pub(super) fn replay(ops: &[Op]) -> Result<Outcome, Error> {
    if ops.contains(&Op::SyncFail) {
        return Err(Error::Operation);
    }
    let dir = tempfile::tempdir().map_err(|_| Error::Storage)?;
    let mut worker = Worker::open(dir.path(), 0)?;
    let mut model = Oracle::default();
    let mut last = None;
    for (index, &op) in ops.iter().enumerate() {
        let span = if model.received == 1 { 2 } else { 1 };
        model.advance(op)?;
        let mut report = None;
        match op {
            Op::Restart => {
                let client = worker.client;
                drop(worker);
                worker = Worker::open(dir.path(), client)?;
            }
            Op::Submit => worker.submit()?,
            Op::Ack | Op::Drop => report = worker.flush(op, span)?,
            Op::Inspect => (),
            Op::SyncFail => return Err(Error::Operation),
        }
        let observed =
            worker.observe(&model, index.checked_add(1).ok_or(Error::Size)?, op, report)?;
        last = Some(observed);
        if observed.failure.is_some() {
            break;
        }
    }
    drop(worker);
    dir.close().map_err(|_| Error::Storage)?;
    last.ok_or(Error::Size)
}

#[cfg(test)]
mod tests;
