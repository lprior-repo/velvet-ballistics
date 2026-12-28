#![forbid(unsafe_code)]

#[cfg(test)]
mod tests {
    use crate::{
        DurableActionOutcome, EventSeq, FjallJournal, IndexStatusState, JournalError, JournalEvent,
        JournalWriteBatch, JournalWriterQueue, StorageLimits,
    };
    use std::sync::Arc;
    use vb_core::{
        ActionId, ActionTicket, RunId, SeqNo, SlotIdx, StepIdx as CoreStepIdx, Taint,
        WorkflowDigest, WorkflowId, ids::StepIdx,
    };

    fn temp_journal() -> crate::test_assertions::TestResult<(tempfile::TempDir, FjallJournal)> {
        let temp = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp.path(), None)?;
        Ok((temp, journal))
    }

    fn temp_journal_with_queue() -> crate::test_assertions::TestResult<(
        tempfile::TempDir,
        FjallJournal,
        Arc<JournalWriterQueue>,
    )> {
        let (temp, journal) = temp_journal()?;
        let queue = Arc::new(JournalWriterQueue::new(8, 4, StorageLimits::DEFAULT)?);
        Ok((temp, journal, queue))
    }

    fn count_action_index_entries(journal: &FjallJournal) -> usize {
        journal.index_action.iter().count()
    }

    fn has_index_entry(
        journal: &FjallJournal,
        action: ActionId,
        run: RunId,
        step: CoreStepIdx,
    ) -> crate::test_assertions::TestResult<bool> {
        let key = crate::keys::index_action_key(action, run, step)?;
        Ok(journal.has_action_index_entry(key)?)
    }

    fn minimal_action_ticket(run: RunId, step: StepIdx, action: ActionId) -> ActionTicket {
        ActionTicket {
            run,
            step,
            seq: SeqNo::ZERO,
            action,
            run_attempt: 1,
            attempt: 1,
            idempotency_key: 0,
            capacity: 1,
            fencing_token: 0,
        }
    }

    fn fabricated_workflow_id_from_digest_for_negative_check(digest: WorkflowDigest) -> WorkflowId {
        let [b0, b1, b2, b3, ..] = digest.as_bytes();
        WorkflowId::new(u32::from_be_bytes([b0, b1, b2, b3]))
    }

    #[test]
    fn append_journaled_action_scheduled_creates_index_entry() -> crate::test_assertions::TestResult
    {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(1);
        let step = StepIdx::new(2);
        let action = ActionId::new(3);

        let event = JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(0),
            step,
            action,
            attempt: 1,
        };
        journal.append_journaled(&event)?;

        check_condition!(
            has_index_entry(&journal, action, run, step)?,
            "ActionScheduled must add a pending action marker at (action, run, step)"
        );
        check_assert_eq!(
            count_action_index_entries(&journal),
            1,
            "index_action must contain exactly one entry",
        );
        Ok(())
    }

    #[test]
    fn append_journaled_action_completed_removes_index_entry() -> crate::test_assertions::TestResult
    {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(2);
        let step = StepIdx::new(5);
        let action = ActionId::new(11);

        journal.append_journaled(&JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(0),
            step,
            action,
            attempt: 1,
        })?;
        check_condition!(
            has_index_entry(&journal, action, run, step)?,
            "marker must exist before completion"
        );

        journal.append_journaled(&JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(1),
            step,
            action,
            attempt: 1,
        })?;
        check_condition!(
            !has_index_entry(&journal, action, run, step)?,
            "ActionCompletedEvent must remove the pending action marker"
        );
        check_assert_eq!(
            count_action_index_entries(&journal),
            0,
            "index_action must be empty after terminal completion",
        );
        Ok(())
    }

    #[test]
    fn append_journaled_action_failed_removes_index_entry() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(3);
        let step = StepIdx::new(7);
        let action = ActionId::new(13);

        journal.append_journaled(&JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(0),
            step,
            action,
            attempt: 1,
        })?;
        journal.append_journaled(&JournalEvent::ActionFailedEvent {
            run,
            seq: EventSeq::new(1),
            step,
            action,
            attempt: 1,
        })?;
        check_condition!(
            !has_index_entry(&journal, action, run, step)?,
            "ActionFailedEvent must remove the pending action marker"
        );
        Ok(())
    }

    #[test]
    fn append_strict_action_scheduled_creates_index_entry() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(4);
        let step = StepIdx::new(8);
        let action = ActionId::new(17);

        journal.append_strict(&JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(0),
            step,
            action,
            attempt: 1,
        })?;
        check_condition!(
            has_index_entry(&journal, action, run, step)?,
            "append_strict ActionScheduled must add the index marker"
        );
        Ok(())
    }

    #[test]
    fn batch_append_event_action_scheduled_creates_index_entry()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(5);
        let step = StepIdx::new(9);
        let action = ActionId::new(19);

        let event = JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(0),
            step,
            action,
            attempt: 1,
        };
        let mut batch = JournalWriteBatch::new(&journal);
        batch.append_event(&event)?;
        batch.commit()?;

        check_condition!(
            has_index_entry(&journal, action, run, step)?,
            "batch-staged ActionScheduled must add the pending action marker"
        );
        Ok(())
    }

    #[test]
    fn batch_append_event_action_completed_removes_index_entry()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(6);
        let step = StepIdx::new(10);
        let action = ActionId::new(23);

        let mut batch = JournalWriteBatch::new(&journal);
        batch.append_event(&JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(0),
            step,
            action,
            attempt: 1,
        })?;
        batch.append_event(&JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(1),
            step,
            action,
            attempt: 1,
        })?;
        batch.commit()?;

        check_condition!(
            !has_index_entry(&journal, action, run, step)?,
            "batch-staged ActionCompleted must remove the pending action marker"
        );
        check_assert_eq!(
            count_action_index_entries(&journal),
            0,
            "no markers must remain after scheduled+completed pair",
        );
        Ok(())
    }

    #[test]
    fn batch_append_event_action_scheduled_ticket_creates_index_entry()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(7);
        let step = StepIdx::new(11);
        let action = ActionId::new(29);
        let ticket = minimal_action_ticket(run, step, action);

        let event = JournalEvent::ActionScheduledTicket {
            run,
            seq: EventSeq::new(0),
            ticket,
            input: SlotIdx::new(0),
            output: SlotIdx::new(1),
            action_abi_digest: WorkflowDigest::from_bytes([0xAB; 32]),
        };
        let mut batch = JournalWriteBatch::new(&journal);
        batch.append_event(&event)?;
        batch.commit()?;

        check_condition!(
            has_index_entry(&journal, action, run, step)?,
            "ActionScheduledTicket must add the pending action marker"
        );
        Ok(())
    }

    #[test]
    fn batch_append_event_action_completed_envelope_removes_index_entry()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(8);
        let step = StepIdx::new(12);
        let action = ActionId::new(31);
        let ticket = minimal_action_ticket(run, step, action);

        let mut batch = JournalWriteBatch::new(&journal);
        batch.append_event(&JournalEvent::ActionScheduledTicket {
            run,
            seq: EventSeq::new(0),
            ticket,
            input: SlotIdx::new(0),
            output: SlotIdx::new(1),
            action_abi_digest: WorkflowDigest::from_bytes([0xAB; 32]),
        })?;
        batch.append_event(&JournalEvent::ActionCompletedEnvelope {
            run,
            seq: EventSeq::new(1),
            ticket,
            output: SlotIdx::new(1),
            outcome: DurableActionOutcome::Ready,
            value: Vec::new(),
            encoded_len: 0,
            taint: Taint::Clean,
            value_digest: [0u8; 32],
            action_abi_digest: WorkflowDigest::from_bytes([0xAB; 32]),
        })?;
        batch.commit()?;

        check_condition!(
            !has_index_entry(&journal, action, run, step)?,
            "ActionCompletedEnvelope must remove the pending action marker"
        );
        Ok(())
    }

    #[test]
    fn batch_append_event_action_abandoned_removes_index_entry()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(9);
        let step = StepIdx::new(13);
        let action = ActionId::new(37);
        let ticket = minimal_action_ticket(run, step, action);

        let mut batch = JournalWriteBatch::new(&journal);
        batch.append_event(&JournalEvent::ActionScheduledTicket {
            run,
            seq: EventSeq::new(0),
            ticket,
            input: SlotIdx::new(0),
            output: SlotIdx::new(1),
            action_abi_digest: WorkflowDigest::from_bytes([0xAB; 32]),
        })?;
        batch.append_event(&JournalEvent::ActionAbandoned {
            run,
            seq: EventSeq::new(1),
            ticket,
        })?;
        batch.commit()?;

        check_condition!(
            !has_index_entry(&journal, action, run, step)?,
            "ActionAbandoned must remove the pending action marker"
        );
        Ok(())
    }

    #[test]
    fn batch_append_event_non_action_events_do_not_touch_index()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(10);
        let workflow = WorkflowDigest::from_bytes([0xCD; 32]);

        let mut batch = JournalWriteBatch::new(&journal);
        batch.append_event(&JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow,
        })?;
        batch.append_event(&JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        })?;
        batch.append_event(&JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::new(0),
            output: SlotIdx::new(2),
        })?;
        batch.commit()?;

        check_assert_eq!(
            count_action_index_entries(&journal),
            0,
            "non-action events must not introduce spurious index entries",
        );
        Ok(())
    }

    #[test]
    fn batch_append_event_run_accepted_does_not_fabricate_admission_indexes()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(10_001);
        let seq = EventSeq::new(55);
        let workflow = WorkflowDigest::from_bytes([0xEF; 32]);
        journal.insert_event_unchecked(&JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(54),
            workflow,
        })?;

        let mut batch = JournalWriteBatch::new(&journal);
        batch.append_event(&JournalEvent::RunAccepted { run, seq, workflow })?;
        batch.commit()?;

        check_assert_eq!(
            journal.run_header(run)?,
            None,
            "RunAccepted event alone must not synthesize a run header",
        );
        let fabricated_workflow_id =
            fabricated_workflow_id_from_digest_for_negative_check(workflow);
        let status_key =
            crate::keys::index_status_key(IndexStatusState::Submitted, seq.get(), run)?;
        let workflow_key = crate::keys::index_workflow_key(fabricated_workflow_id, run)?;
        check_condition!(
            !journal.has_status_index_entry(status_key)?,
            "RunAccepted event alone must not use seq as an admission timestamp",
        );
        check_condition!(
            !journal.has_workflow_index_entry(workflow_key)?,
            "RunAccepted event alone must not derive WorkflowId from digest bytes",
        );
        Ok(())
    }

    #[test]
    fn append_strict_batch_action_lifecycle_maintains_index() -> crate::test_assertions::TestResult
    {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(11);
        let step = StepIdx::new(14);
        let action = ActionId::new(41);

        let scheduled = JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(0),
            step,
            action,
            attempt: 1,
        };
        let completed = JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(1),
            step,
            action,
            attempt: 1,
        };

        journal.append_strict_batch(&[scheduled])?;
        check_condition!(
            has_index_entry(&journal, action, run, step)?,
            "ActionScheduled in strict batch must add the marker",
        );

        journal.append_strict_batch(&[completed])?;
        check_condition!(
            !has_index_entry(&journal, action, run, step)?,
            "ActionCompletedEvent in strict batch must remove the marker",
        );
        Ok(())
    }

    #[test]
    fn queued_flush_batch_action_lifecycle_maintains_index() -> crate::test_assertions::TestResult {
        let (_temp, journal, queue) = temp_journal_with_queue()?;
        let run = RunId::new(12);
        let step = StepIdx::new(15);
        let action = ActionId::new(43);

        queue.enqueue_journaled(JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(0),
            step,
            action,
            attempt: 1,
        })?;
        queue.enqueue_journaled(JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(1),
            step,
            action,
            attempt: 1,
        })?;

        let report = queue.drain_all(&journal)?;
        check_assert_eq!(report.written, 2, "queue must report 2 events flushed");

        check_condition!(
            !has_index_entry(&journal, action, run, step)?,
            "queued + drained lifecycle pair must leave the index empty",
        );
        check_assert_eq!(
            count_action_index_entries(&journal),
            0,
            "queued lifecycle pair must not leave stale pending entries",
        );
        Ok(())
    }

    #[test]
    fn queued_flush_batch_action_scheduled_alone_creates_index_entry()
    -> crate::test_assertions::TestResult {
        let (_temp, journal, queue) = temp_journal_with_queue()?;
        let run = RunId::new(13);
        let step = StepIdx::new(16);
        let action = ActionId::new(47);

        queue.enqueue_journaled(JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(0),
            step,
            action,
            attempt: 1,
        })?;
        queue.drain_all(&journal)?;

        check_condition!(
            has_index_entry(&journal, action, run, step)?,
            "queued ActionScheduled must add the index marker after drain",
        );
        Ok(())
    }

    #[test]
    fn duplicate_action_scheduled_does_not_duplicate_index_entry()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(14);
        let step = StepIdx::new(17);
        let action = ActionId::new(53);

        journal.append_journaled(&JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(0),
            step,
            action,
            attempt: 1,
        })?;
        check_condition!(has_index_entry(&journal, action, run, step)?);

        let duplicate_result = journal.append_journaled(&JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(0),
            step,
            action,
            attempt: 1,
        });
        check_condition!(
            matches!(duplicate_result, Err(JournalError::DuplicateEvent { .. })),
            "duplicate ActionScheduled at same seq must be rejected, got {:?}",
            duplicate_result,
        );
        check_condition!(
            has_index_entry(&journal, action, run, step)?,
            "rejected duplicate must not disturb existing marker",
        );
        check_assert_eq!(
            count_action_index_entries(&journal),
            1,
            "index must contain exactly one entry (Fjall last-write-wins)",
        );
        Ok(())
    }
}
