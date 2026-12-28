mod ops;

use crate::{
    constants::MAX_RUN_EVENTS,
    error::JournalError,
    journal::{FjallJournal, append_baseline, append_place},
    keys::{decode_run_event_key, run_event_key, run_prefix_key},
    snapshots::decode_snapshot_seq,
    types::EventSeq,
};
use fjall::Readable;
use vb_core::RunId;

impl FjallJournal {
    pub(crate) fn check_append_baseline(
        &self,
        run: RunId,
        seq: EventSeq,
    ) -> Result<(), JournalError> {
        // Snapshots on complete histories are replay optimizations, not fences.
        // Sequence zero, once present, cannot be removed by the current writer.
        if self
            .events
            .contains_key(run_event_key(run, EventSeq::ZERO)?)?
        {
            return Ok(());
        }
        let view = self.database.snapshot();
        let Some(snapshot_row) = self.latest_snapshot_row(&view, run) else {
            return Ok(());
        };
        let snapshot_seq = decode_snapshot_seq(snapshot_row.key()?.as_ref(), run)?;
        let first_kept = match view.prefix(&self.events, run_prefix_key(run)?).next() {
            Some(row) => Some(decode_run_event_key(row.key()?.as_ref(), run)?.1.get()),
            None => None,
        };
        let baseline = append_baseline::baseline(snapshot_seq.get(), first_kept);
        if !append_baseline::may_append(seq.get(), baseline) {
            return Err(JournalError::AppendBeforeRetainedBaseline {
                run,
                seq,
                baseline: EventSeq::new(baseline),
            });
        }
        Ok(())
    }

    /// Refuses a row that no replay could read back: one behind a hole, or one more than
    /// a start reads. The caller holds the write lock and says what its batch already has.
    pub(crate) fn check_append_place(
        &self,
        run: RunId,
        seq: EventSeq,
        previous_staged: bool,
    ) -> Result<(), JournalError> {
        let held = previous_staged || self.holds_row_before(run, seq)?;
        let snapshot = if held {
            None
        } else {
            self.latest_snapshot_seq(run)?
        };
        if !append_place::continues(seq.get(), held, snapshot) {
            return Err(JournalError::SequenceGap {
                expected: self.next_free_seq(run, snapshot)?,
                actual: seq,
            });
        }
        self.check_append_room(run, seq)
    }

    fn holds_row_before(&self, run: RunId, seq: EventSeq) -> Result<bool, JournalError> {
        let Some(previous) = seq.get().checked_sub(1) else {
            return Ok(false);
        };
        let key = run_event_key(run, EventSeq::new(previous))?;
        Ok(self.events.contains_key(key)?)
    }

    fn latest_snapshot_seq(&self, run: RunId) -> Result<Option<u64>, JournalError> {
        let view = self.database.snapshot();
        let Some(row) = self.latest_snapshot_row(&view, run) else {
            return Ok(None);
        };
        let seq = decode_snapshot_seq(row.key()?.as_ref(), run)?;
        Ok(Some(seq.get()))
    }

    fn next_free_seq(&self, run: RunId, snapshot: Option<u64>) -> Result<EventSeq, JournalError> {
        let view = self.database.snapshot();
        match view.prefix(&self.events, run_prefix_key(run)?).next_back() {
            Some(row) => crate::codec::next_seq(decode_run_event_key(row.key()?.as_ref(), run)?.1),
            None => match snapshot {
                Some(last) => crate::codec::next_seq(EventSeq::new(last)),
                None => Ok(EventSeq::ZERO),
            },
        }
    }

    fn check_append_room(&self, run: RunId, seq: EventSeq) -> Result<(), JournalError> {
        if append_place::has_room(seq.get(), 0, MAX_RUN_EVENTS) {
            return Ok(());
        }
        let view = self.database.snapshot();
        let first_kept = match view.prefix(&self.events, run_prefix_key(run)?).next() {
            Some(row) => decode_run_event_key(row.key()?.as_ref(), run)?.1.get(),
            None => seq.get(),
        };
        if append_place::has_room(seq.get(), first_kept, MAX_RUN_EVENTS) {
            return Ok(());
        }
        let limit = usize::try_from(MAX_RUN_EVENTS).map_err(|_| JournalError::SequenceOverflow)?;
        Err(JournalError::TooManyEvents {
            run,
            limit,
            observed: limit.saturating_add(1),
        })
    }

    pub fn persist_strict(&self) -> Result<(), JournalError> {
        #[cfg(test)]
        if self.consume_persist_failure_for_test() {
            return Err(JournalError::StrictDurabilityFailed);
        }
        self.disk.sync(&self.database)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Barrier};
    use std::thread;

    use crate::{
        constants::DIGEST_BYTES, error::JournalError, events::JournalEvent, journal::FjallJournal,
        types::EventSeq,
    };
    use vb_core::{RunId, WorkflowDigest};

    fn run_accepted_event(run: RunId, seq: u64) -> JournalEvent {
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(seq),
            workflow: WorkflowDigest::from_bytes([0x11; DIGEST_BYTES]),
        }
    }

    fn open_temp_journal() -> Result<(tempfile::TempDir, Arc<FjallJournal>), String> {
        let dir = tempfile::tempdir().map_err(|e| format!("tempdir failed: {e}"))?;
        let journal =
            FjallJournal::open(dir.path(), None).map_err(|e| format!("open failed: {e}"))?;
        Ok((dir, Arc::new(journal)))
    }

    #[test]
    fn append_strict_concurrent_same_key_allows_only_one_winner() -> Result<(), String> {
        let (_dir, journal) = open_temp_journal()?;
        let run = RunId::new(41);
        let event = run_accepted_event(run, 0);
        let barrier = Arc::new(Barrier::new(4));
        let mut handles = Vec::with_capacity(4);

        for _ in 0..4usize {
            let journal_ref = Arc::clone(&journal);
            let barrier_ref = Arc::clone(&barrier);
            let event_copy = event.clone();
            handles.push(thread::spawn(move || {
                let _wait = barrier_ref.wait();
                journal_ref.append_strict(&event_copy)
            }));
        }

        let mut ok_count = 0usize;
        let mut dup_count = 0usize;
        for handle in handles {
            let outcome = handle
                .join()
                .map_err(|_| String::from("worker thread panicked"))?;
            match outcome {
                Ok(()) => ok_count = ok_count.saturating_add(1),
                Err(JournalError::DuplicateEvent {
                    run: dup_run,
                    seq: dup_seq,
                }) if dup_run == run && dup_seq == EventSeq::new(0) => {
                    dup_count = dup_count.saturating_add(1);
                }
                Err(other) => return Err(format!("unexpected error: {other}")),
            }
        }

        if ok_count != 1 || dup_count != 3 {
            return Err(format!(
                "expected 1 ok and 3 DuplicateEvent, got ok={ok_count} dup={dup_count}"
            ));
        }
        let stored = journal
            .events_for_run(run)
            .map_err(|e| format!("events_for_run failed: {e}"))?;
        if stored.len() != 1 {
            return Err(format!("expected 1 stored event, got {}", stored.len()));
        }
        Ok(())
    }

    #[test]
    fn append_strict_batch_concurrent_same_key_allows_only_one_winner() -> Result<(), String> {
        let (_dir, journal) = open_temp_journal()?;
        let run = RunId::new(42);
        let event = run_accepted_event(run, 0);
        let barrier = Arc::new(Barrier::new(4));
        let mut handles = Vec::with_capacity(4);

        for _ in 0..4usize {
            let journal_ref = Arc::clone(&journal);
            let barrier_ref = Arc::clone(&barrier);
            let event_copy = event.clone();
            handles.push(thread::spawn(move || {
                let _wait = barrier_ref.wait();
                journal_ref.append_strict_batch(std::slice::from_ref(&event_copy))
            }));
        }

        let mut ok_count = 0usize;
        let mut dup_count = 0usize;
        for handle in handles {
            let outcome = handle
                .join()
                .map_err(|_| String::from("worker thread panicked"))?;
            match outcome {
                Ok(()) => ok_count = ok_count.saturating_add(1),
                Err(JournalError::DuplicateEvent {
                    run: dup_run,
                    seq: dup_seq,
                }) if dup_run == run && dup_seq == EventSeq::new(0) => {
                    dup_count = dup_count.saturating_add(1);
                }
                Err(other) => return Err(format!("unexpected error: {other}")),
            }
        }

        if ok_count != 1 || dup_count != 3 {
            return Err(format!(
                "expected 1 ok and 3 DuplicateEvent, got ok={ok_count} dup={dup_count}"
            ));
        }
        let stored = journal
            .events_for_run(run)
            .map_err(|e| format!("events_for_run failed: {e}"))?;
        if stored.len() != 1 {
            return Err(format!("expected 1 stored event, got {}", stored.len()));
        }
        Ok(())
    }

    #[test]
    fn append_strict_batch_and_journaled_serialize_on_write_lock() -> Result<(), String> {
        let (_dir, journal) = open_temp_journal()?;
        let run = RunId::new(43);
        let event = run_accepted_event(run, 0);
        let barrier = Arc::new(Barrier::new(3));

        let j1 = Arc::clone(&journal);
        let b1 = Arc::clone(&barrier);
        let e1 = event.clone();
        let h1 = thread::spawn(move || {
            let _wait = b1.wait();
            j1.append_strict(&e1)
        });

        let j2 = Arc::clone(&journal);
        let b2 = Arc::clone(&barrier);
        let e2 = event.clone();
        let h2 = thread::spawn(move || {
            let _wait = b2.wait();
            j2.append_strict_batch(std::slice::from_ref(&e2))
        });

        let j3 = Arc::clone(&journal);
        let b3 = Arc::clone(&barrier);
        let h3 = thread::spawn(move || {
            let _wait = b3.wait();
            j3.append_journaled(&event)
        });

        let mut ok_count = 0usize;
        let mut dup_count = 0usize;
        for handle in [h1, h2, h3] {
            let outcome = handle
                .join()
                .map_err(|_| String::from("worker thread panicked"))?;
            match outcome {
                Ok(()) => ok_count = ok_count.saturating_add(1),
                Err(JournalError::DuplicateEvent {
                    run: dup_run,
                    seq: dup_seq,
                }) if dup_run == run && dup_seq == EventSeq::new(0) => {
                    dup_count = dup_count.saturating_add(1);
                }
                Err(other) => return Err(format!("unexpected error: {other}")),
            }
        }

        if ok_count != 1 || dup_count != 2 {
            return Err(format!(
                "expected 1 ok and 2 DuplicateEvent across strict/batch/journaled, got ok={ok_count} dup={dup_count}"
            ));
        }
        Ok(())
    }
}
