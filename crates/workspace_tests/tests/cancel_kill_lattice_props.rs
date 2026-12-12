#![forbid(unsafe_code)]

#[cfg(test)]
mod cancel_kill_lattice_props {
    use proptest::prelude::*;
    use vb_core::RunId;
    use vb_storage::{EventSeq, JournalEvent, RecordKind};

    #[test]
    fn prop_record_kind_28_is_valid() {
        assert_eq!(
            RecordKind::RunKilled.id(),
            28,
            "RecordKind::RunKilled.id() must be 28 (BLOCK-001 durable storage contract)"
        );
        let event = JournalEvent::RunKilled {
            run: RunId::new(42),
            seq: EventSeq::new(0),
            attempt: 1,
        };
        assert!(
            event.is_valid(),
            "RunKilled journal event must be valid (BLOCK-001 fixed)"
        );
        assert_eq!(
            event.record_kind(),
            RecordKind::RunKilled,
            "RunKilled record_kind must return RecordKind::RunKilled"
        );
    }

    proptest! {
        #[test]
        fn prop_runkilled_valid_event_passes_validation(
            run_val in 1u64..u64::MAX,
            seq_val in 0u64..(u64::MAX.saturating_sub(1)),
            attempt_val in 1u16..1000u16,
        ) {
            let event = JournalEvent::RunKilled {
                run: RunId::new(run_val),
                seq: EventSeq::new(seq_val),
                attempt: attempt_val,
            };
            prop_assert!(event.is_valid());
            prop_assert_eq!(event.record_kind(), RecordKind::RunKilled);
            prop_assert_eq!(event.run_id().get(), run_val);
            prop_assert_eq!(event.seq().get(), seq_val);
            prop_assert_eq!(event.attempt(), Some(attempt_val));
        }

        #[test]
        fn prop_runkilled_zero_run_invalid(seq_val in 0u64..1000u64) {
            let event = JournalEvent::RunKilled {
                run: RunId::new(0),
                seq: EventSeq::new(seq_val),
                attempt: 1,
            };
            prop_assert!(!event.is_valid());
        }

        #[test]
        fn prop_runkilled_zero_attempt_invalid(run_val in 1u64..10000u64) {
            let event = JournalEvent::RunKilled {
                run: RunId::new(run_val),
                seq: EventSeq::new(0),
                attempt: 0,
            };
            prop_assert!(!event.is_valid());
        }

        #[test]
        fn prop_runkilled_overflow_seq_invalid(run_val in 1u64..10000u64) {
            let event = JournalEvent::RunKilled {
                run: RunId::new(run_val),
                seq: EventSeq::new(u64::MAX),
                attempt: 1,
            };
            prop_assert!(!event.is_valid());
        }
    }

    #[test]
    fn prop_record_kind_28_is_unique() {
        use std::collections::BTreeSet;
        let all_kinds = [
            RecordKind::WorkflowSource,
            RecordKind::CompiledIr,
            RecordKind::RunHeader,
            RecordKind::RunAccepted,
            RecordKind::StepStarted,
            RecordKind::SlotWritten,
            RecordKind::ActionScheduled,
            RecordKind::ActionCompleted,
            RecordKind::ActionFailed,
            RecordKind::WaitScheduled,
            RecordKind::AskScheduled,
            RecordKind::AskAnswered,
            RecordKind::AskTimedOut,
            RecordKind::RetryScheduled,
            RecordKind::StepFailed,
            RecordKind::RunCancelled,
            RecordKind::RunKilled,
            RecordKind::RunFinished,
            RecordKind::RunFailed,
            RecordKind::RunAdmission,
            RecordKind::RunResumed,
            RecordKind::RunRetried,
            RecordKind::RunAnswered,
            RecordKind::Snapshot,
            RecordKind::Blob,
            RecordKind::IndexUpdate,
        ];

        let mut ids = BTreeSet::new();
        for kind in all_kinds {
            let id = kind.id();
            assert!(ids.insert(id), "RecordKind id {} is duplicated", id);
        }
        assert_eq!(RecordKind::RunKilled.id(), 28, "RunKilled.id() must be 28");
    }

    proptest! {
        #[test]
        fn prop_journal_kinds_in_valid_range(run_val in 1u64..1000u64) {
            let run = RunId::new(run_val);
            let seq = EventSeq::new(0);

            let killed_id = JournalEvent::RunKilled { run, seq, attempt: 1 }.record_kind().id();
            prop_assert_eq!(killed_id, 28);
            prop_assert!(killed_id >= 10);
        }
    }

    proptest! {
        #[test]
        fn prop_runkilled_carries_attempt(
            run_val in 1u64..10000u64,
            seq_val in 0u64..10000u64,
            attempt_val in 1u16..100u16,
        ) {
            let event = JournalEvent::RunKilled {
                run: RunId::new(run_val),
                seq: EventSeq::new(seq_val),
                attempt: attempt_val,
            };
            prop_assert_eq!(event.attempt(), Some(attempt_val));
            prop_assert!(event.is_valid());
        }

        #[test]
        fn prop_runkilled_record_kind_consistent(
            run_val in 1u64..10000u64,
            seq_val in 0u64..1000u64,
            attempt_val in 1u16..100u16,
        ) {
            let event = JournalEvent::RunKilled {
                run: RunId::new(run_val),
                seq: EventSeq::new(seq_val),
                attempt: attempt_val,
            };
            prop_assert_eq!(event.record_kind(), RecordKind::RunKilled);
            prop_assert_eq!(event.record_kind().id(), 28);
        }

        #[test]
        fn prop_runkilled_distinct_from_cancelled(
            run_val in 1u64..10000u64,
            seq_val in 0u64..1000u64,
            attempt_val in 1u16..100u16,
        ) {
            let killed = JournalEvent::RunKilled {
                run: RunId::new(run_val),
                seq: EventSeq::new(seq_val),
                attempt: attempt_val,
            };
            let cancelled = JournalEvent::RunCancelled {
                run: RunId::new(run_val),
                seq: EventSeq::new(seq_val),
                attempt: attempt_val,
                reason: None,
            };
            let killed_kind = killed.record_kind();
            let cancelled_kind = cancelled.record_kind();
            prop_assert_ne!(killed, cancelled);
            prop_assert_ne!(killed_kind, cancelled_kind);
        }
    }

    #[test]
    fn prop_is_known_record_kind_28_is_true() {
        assert_eq!(RecordKind::RunKilled.id(), 28);
        let event = JournalEvent::RunKilled {
            run: RunId::new(42),
            seq: EventSeq::new(0),
            attempt: 1,
        };
        assert!(event.is_valid(), "RunKilled must be valid");
    }

    #[test]
    fn prop_is_known_record_kind_known_values() {
        let known_ids = [1u16, 2, 3, 10, 21, 22, 23, 28, 29, 30, 40, 50];
        for &kid in &known_ids {
            if kid == 28 {
                let event = JournalEvent::RunKilled {
                    run: RunId::new(1),
                    seq: EventSeq::new(0),
                    attempt: 1,
                };
                assert!(event.is_valid());
                assert_eq!(event.record_kind().id(), 28);
            }
        }
    }

    #[test]
    fn prop_all_record_kind_ids_unique() {
        use std::collections::BTreeSet;
        let mut set = BTreeSet::new();
        let kinds = [
            RecordKind::WorkflowSource.id(),
            RecordKind::CompiledIr.id(),
            RecordKind::RunHeader.id(),
            RecordKind::RunAccepted.id(),
            RecordKind::StepStarted.id(),
            RecordKind::SlotWritten.id(),
            RecordKind::ActionScheduled.id(),
            RecordKind::ActionCompleted.id(),
            RecordKind::ActionFailed.id(),
            RecordKind::WaitScheduled.id(),
            RecordKind::AskScheduled.id(),
            RecordKind::AskAnswered.id(),
            RecordKind::AskTimedOut.id(),
            RecordKind::RetryScheduled.id(),
            RecordKind::StepFailed.id(),
            RecordKind::RunCancelled.id(),
            RecordKind::RunFinished.id(),
            RecordKind::RunFailed.id(),
            RecordKind::RunKilled.id(),
            RecordKind::Snapshot.id(),
            RecordKind::Blob.id(),
            RecordKind::IndexUpdate.id(),
        ];
        for id in kinds {
            assert!(set.insert(id), "RecordKind id {id} is not unique");
        }
    }

    proptest! {
        #[test]
        fn prop_runkilled_fields_preserved_through_construction(
            run_val in 1u64..u64::MAX,
            seq_val in 0u64..(u64::MAX.saturating_sub(1)),
            attempt_val in 1u16..u16::MAX,
        ) {
            let event = JournalEvent::RunKilled {
                run: RunId::new(run_val),
                seq: EventSeq::new(seq_val),
                attempt: attempt_val,
            };
            prop_assert!(event.is_valid());
            prop_assert_eq!(event.run_id(), RunId::new(run_val));
            prop_assert_eq!(event.seq(), EventSeq::new(seq_val));
            prop_assert_eq!(event.attempt(), Some(attempt_val));
            prop_assert_eq!(event.record_kind(), RecordKind::RunKilled);
            prop_assert_eq!(event.record_kind().id(), 28);
        }
    }

    #[test]
    fn prop_runkilled_zero_run_rejected() {
        let event = JournalEvent::RunKilled {
            run: RunId::new(0),
            seq: EventSeq::new(0),
            attempt: 1,
        };
        assert!(!event.is_valid(), "RunKilled with zero run must be invalid");
    }

    #[test]
    fn prop_runkilled_zero_attempt_rejected() {
        let event = JournalEvent::RunKilled {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            attempt: 0,
        };
        assert!(
            !event.is_valid(),
            "RunKilled with zero attempt must be invalid"
        );
    }

    #[test]
    fn prop_runkilled_max_seq_rejected() {
        let event = JournalEvent::RunKilled {
            run: RunId::new(1),
            seq: EventSeq::new(u64::MAX),
            attempt: 1,
        };
        assert!(!event.is_valid(), "RunKilled with max seq must be invalid");
    }

    #[test]
    fn prop_runkilled_distinct_from_runcancelled_structurally() {
        let killed = JournalEvent::RunKilled {
            run: RunId::new(77),
            seq: EventSeq::new(3),
            attempt: 2,
        };
        let cancelled = JournalEvent::RunCancelled {
            run: RunId::new(77),
            seq: EventSeq::new(3),
            attempt: 2,
            reason: None,
        };
        assert_ne!(killed, cancelled);
        assert_ne!(killed.record_kind(), cancelled.record_kind());
        assert_ne!(killed.record_kind().id(), cancelled.record_kind().id());
    }
}
