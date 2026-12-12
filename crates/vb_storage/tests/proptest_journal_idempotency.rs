#![forbid(unsafe_code)]

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;
use vb_core::{RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

proptest! {
    #[test]
    fn proptest_journal_append_replay_idempotency(
        run_val in 1u64..10000u64,
        event_count in 1u16..50u16,
    ) {
        let temp = tempfile::tempdir()
            .map_err(|e| TestCaseError::fail(format!("tempdir: {e}")))?;
        let journal = FjallJournal::open(temp.path(), None)
            .map_err(|e| TestCaseError::fail(format!("journal open: {e}")))?;
        let run = RunId::new(run_val);

        let mut events = Vec::new();
        for i in 0..event_count {
            let ev = JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(u64::from(i)),
                step: StepIdx::new(i),
                attempt: 1,
            };
            events.push(ev);
        }

        journal
            .append_strict_batch(&events)
            .map_err(|e| TestCaseError::fail(format!("append batch: {e}")))?;
        let replayed = journal
            .events_for_run(run)
            .map_err(|e| TestCaseError::fail(format!("replay: {e}")))?;

        prop_assert_eq!(replayed.len(), usize::from(event_count),
            "replayed event count must match appended count");
        for (i, (ev, expected)) in replayed.iter().zip(events.iter()).enumerate() {
            let expected_seq = u64::try_from(i)
                .map_err(|e| TestCaseError::fail(format!("seq index overflow: {e}")))?;
            prop_assert_eq!(ev.run_id(), run,
                "replayed event must have same run id");
            prop_assert_eq!(ev.seq(), EventSeq::new(expected_seq),
                "replayed event must have correct sequence");
            prop_assert_eq!(ev, expected,
                "replayed event must be identical to appended event");
        }
    }

    #[test]
    fn proptest_journal_replay_persists_across_reopen(
        run_val in 1u64..1000u64,
        event_count in 1u16..20u16,
    ) {
        let temp = tempfile::tempdir()
            .map_err(|e| TestCaseError::fail(format!("tempdir: {e}")))?;
        let run = RunId::new(run_val);

        let events: Vec<JournalEvent> = (0..event_count)
            .map(|i| JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(u64::from(i)),
                step: StepIdx::new(i),
                attempt: 1,
            })
            .collect();

        {
            let journal = FjallJournal::open(temp.path(), None)
                .map_err(|e| TestCaseError::fail(format!("journal open: {e}")))?;
            journal
                .append_strict_batch(&events)
                .map_err(|e| TestCaseError::fail(format!("append batch: {e}")))?;
        }

        let journal = FjallJournal::open(temp.path(), None)
            .map_err(|e| TestCaseError::fail(format!("journal reopen: {e}")))?;
        let replayed = journal
            .events_for_run(run)
            .map_err(|e| TestCaseError::fail(format!("replay after reopen: {e}")))?;

        prop_assert_eq!(replayed.len(), usize::from(event_count),
            "replay after reopen must yield correct count");
        for (ev, expected) in replayed.iter().zip(events.iter()) {
            prop_assert_eq!(ev, expected,
                "replayed event after reopen must be identical");
        }
    }

    #[test]
    fn proptest_journal_mixed_kinds_replay_idempotency(
        run_val in 1u64..1000u64,
    ) {
        let temp = tempfile::tempdir()
            .map_err(|e| TestCaseError::fail(format!("tempdir: {e}")))?;
        let journal = FjallJournal::open(temp.path(), None)
            .map_err(|e| TestCaseError::fail(format!("journal open: {e}")))?;
        let run = RunId::new(run_val);
        let digest = WorkflowDigest::from_bytes([0x42; 32]);

        let events = vec![
            JournalEvent::RunAccepted {
                run,
                seq: EventSeq::new(0),
                workflow: digest,
            },
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::new(0),
                attempt: 1,
            },
            JournalEvent::SlotWrittenEvent {
                run,
                seq: EventSeq::new(2),
                slot: SlotIdx::new(0),
                value: None,
                extra: None,
                attempt: 1,
            },
            JournalEvent::RunFinished {
                run,
                seq: EventSeq::new(3),
                result: SlotIdx::new(0),
                attempt: 1,
            },
        ];

        journal
            .append_strict_batch(&events)
            .map_err(|e| TestCaseError::fail(format!("append mixed batch: {e}")))?;
        let replayed = journal
            .events_for_run(run)
            .map_err(|e| TestCaseError::fail(format!("replay mixed: {e}")))?;

        prop_assert_eq!(replayed.len(), 4,
            "mixed-kinds replay must yield all four events");
        for (i, (ev, expected)) in replayed.iter().zip(events.iter()).enumerate() {
            prop_assert_eq!(ev, expected,
                "mixed-kinds replay event {} must be identical", i);
        }
    }

    #[test]
    fn proptest_journal_duplicate_append_yields_distinct_events(
        run_val in 1u64..1000u64,
    ) {
        let temp = tempfile::tempdir()
            .map_err(|e| TestCaseError::fail(format!("tempdir: {e}")))?;
        let journal = FjallJournal::open(temp.path(), None)
            .map_err(|e| TestCaseError::fail(format!("journal open: {e}")))?;
        let run = RunId::new(run_val);

        let ev1 = JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(0),
            slot: SlotIdx::new(0),
            value: None,
            extra: None,
            attempt: 1,
        };

        let ev2 = JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(1),
            slot: SlotIdx::new(0),
            value: None,
            extra: None,
            attempt: 1,
        };

        journal
            .append_journaled(&ev1)
            .map_err(|e| TestCaseError::fail(format!("append first: {e}")))?;
        journal
            .append_journaled(&ev2)
            .map_err(|e| TestCaseError::fail(format!("append duplicate content: {e}")))?;

        let replayed = journal
            .events_for_run(run)
            .map_err(|e| TestCaseError::fail(format!("replay duplicates: {e}")))?;

        prop_assert_eq!(replayed.len(), 2,
            "both duplicate-content events must be replayed");
        let first = replayed
            .first()
            .ok_or_else(|| TestCaseError::fail("missing first replayed event"))?;
        let second = replayed
            .get(1)
            .ok_or_else(|| TestCaseError::fail("missing second replayed event"))?;
        prop_assert_eq!(first.seq(), EventSeq::new(0));
        prop_assert_eq!(second.seq(), EventSeq::new(1));
    }
}
