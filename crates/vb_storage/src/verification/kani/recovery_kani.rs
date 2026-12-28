#![forbid(unsafe_code)]

#[cfg(kani)]
mod kani_harnesses {
    use crate::recovery::RecoveryError;
    use crate::recovery::hydrate::{
        hydrate_run_frame, hydrate_run_frame_from_events, hydrate_snapshot_tail_run_matches,
    };
    use crate::recovery::hydrate_support::derive_dimensions_from_snapshot_and_tail;
    use crate::recovery::replay::summary::derive::reject_workflow_digest_mismatch;
    use crate::recovery::types::RunSnapshot as VbRunSnapshot;
    use crate::{EventSeq, JournalEvent};
    use kani_support::fixed_random_state;
    use vb_core::{RunId, StepIdx, WorkflowDigest};

    // Keep the stub signature checked even when compiling other proofs without -Z stubbing.
    const _: fn() -> std::hash::RandomState = fixed_random_state;

    #[derive(kani::Arbitrary)]
    struct ArbitraryRunSnapshot {
        run_id: u64,
        seq_no: u64,
        workflow_digest: [u8; 32],
    }

    impl ArbitraryRunSnapshot {
        fn to_vb_snapshot(&self) -> VbRunSnapshot {
            VbRunSnapshot {
                run: RunId::new(self.run_id),
                seq: EventSeq::new(self.seq_no),
                workflow: WorkflowDigest::from_bytes(self.workflow_digest),
                slots: Vec::new(),
                taint: Vec::new(),
            }
        }
    }

    #[kani::proof]
    #[kani::unwind(5)]
    fn hydrate_run_frame_precond_run_id_mismatch() {
        let arbitrary_snapshot: ArbitraryRunSnapshot = kani::any();
        let snapshot = arbitrary_snapshot.to_vb_snapshot();
        let run_id: RunId = kani::any();

        let tail_event = JournalEvent::RunAccepted {
            run: run_id,
            seq: EventSeq::new(1),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
        };
        let tail_events = vec![tail_event];

        assert_eq!(
            hydrate_snapshot_tail_run_matches(&snapshot, &tail_events, run_id),
            snapshot.run == run_id
        );
    }

    // The first RunAccepted determines the outcome. A single event covers both branches.
    // Digest comparisons traverse up to 32 bytes plus the exit check.
    #[kani::proof]
    #[kani::unwind(33)]
    fn hydrate_run_frame_precond_snapshot_digest_mismatch() {
        let expected: WorkflowDigest = kani::any();
        let workflow: WorkflowDigest = kani::any();
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(2),
            workflow,
        };
        // RunAccepted can only yield () or a pair of digests. Borrow the
        // result to avoid expanding recursive, unrelated RecoveryError drops.
        let result =
            core::mem::ManuallyDrop::new(reject_workflow_digest_mismatch(&[event], expected));
        if expected == workflow {
            assert!(result.is_ok());
        } else {
            assert!(
                matches!(*result, Err(RecoveryError::CompiledIrDigestMismatch {expected: e, found: f}) if e == expected && f == workflow)
            );
        }
    }

    // Kani #5101. Fixed keys do not establish any iteration-order property.
    #[kani::proof]
    #[kani::stub(std::hash::RandomState::new, fixed_random_state)]
    #[kani::unwind(5)]
    fn hydrate_run_frame_precond_tail_seq_gap() {
        let run_id = RunId::new(1);
        let seq = EventSeq::new(1);

        let snapshot = VbRunSnapshot {
            run: run_id,
            seq,
            workflow: WorkflowDigest::from_bytes([1u8; 32]),
            slots: Vec::new(),
            taint: Vec::new(),
        };

        let run_accepted = JournalEvent::RunAccepted {
            run: run_id,
            seq: EventSeq::new(2),
            workflow: WorkflowDigest::from_bytes([1u8; 32]),
        };
        let step_started = JournalEvent::StepStarted {
            run: run_id,
            seq: EventSeq::new(4),
            step: StepIdx::new(0),
            attempt: 1u16,
        };
        let tail_events = vec![run_accepted, step_started];

        let result = hydrate_run_frame(&snapshot, &tail_events, run_id);

        kani::assert(
            result.is_err(),
            "hydrate_run_frame must return Err when tail events have a sequence gap",
        );
    }

    #[kani::proof]
    #[kani::unwind(5)]
    fn hydrate_run_frame_precond_tail_run_mismatch() {
        let snapshot_run = RunId::new(1);
        let tail_run = RunId::new(2);

        let snapshot = VbRunSnapshot {
            run: snapshot_run,
            seq: EventSeq::new(1),
            workflow: WorkflowDigest::from_bytes([1u8; 32]),
            slots: Vec::new(),
            taint: Vec::new(),
        };

        let run_accepted = JournalEvent::RunAccepted {
            run: tail_run,
            seq: EventSeq::new(2),
            workflow: WorkflowDigest::from_bytes([1u8; 32]),
        };
        let tail_events = vec![run_accepted];

        assert!(!hydrate_snapshot_tail_run_matches(
            &snapshot,
            &tail_events,
            snapshot_run
        ));
    }

    // `checked_add(1)` overflows only at the final StepIdx value. Keep the
    // overflow boundary fixed so CBMC can prove the checked arithmetic directly.
    #[kani::proof]
    #[kani::unwind(2)]
    fn hydrate_run_frame_overflow_dimension() {
        let run = RunId::new(1);
        let snapshot = VbRunSnapshot {
            run,
            seq: EventSeq::new(1),
            workflow: WorkflowDigest::from_bytes([0; 32]),
            slots: Vec::new(),
            taint: Vec::new(),
        };
        let step = StepIdx::new(u16::MAX);
        let event = JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(2),
            step,
            attempt: 1,
        };
        // The single-row tail and empty snapshot slots bound every collection
        // traversal. Borrow the result so the proof does not expand drops for
        // unrelated recursive RecoveryError variants.
        let result = core::mem::ManuallyDrop::new(derive_dimensions_from_snapshot_and_tail(
            &snapshot,
            &[event],
            run,
            &[],
        ));
        assert!(matches!(
            &*result,
            Err(RecoveryError::FrameDimensionOverflow { run: actual }) if *actual == run
        ));
    }

    // The companion harness above proves the sole overflow value. This keeps
    // every other u16 step symbolic and checks the exact count and first step.
    #[kani::proof]
    #[kani::unwind(2)]
    fn hydrate_run_frame_dimension_nonoverflow() {
        let run = RunId::new(1);
        let snapshot = VbRunSnapshot {
            run,
            seq: EventSeq::new(1),
            workflow: WorkflowDigest::from_bytes([0; 32]),
            slots: Vec::new(),
            taint: Vec::new(),
        };
        let step: StepIdx = kani::any();
        if step.get() == u16::MAX {
            return;
        }
        let event = JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(2),
            step,
            attempt: 1,
        };
        let result = core::mem::ManuallyDrop::new(derive_dimensions_from_snapshot_and_tail(
            &snapshot,
            &[event],
            run,
            &[],
        ));
        assert!(matches!(
            &*result,
            Ok((count, slots, first))
                if u32::from(*count) == u32::from(step.get()) + 1
                    && *slots == 0
                    && *first == step
        ));
    }

    // Kani #5101. Fixed keys do not establish any iteration-order property.
    #[kani::proof]
    #[kani::stub(std::hash::RandomState::new, fixed_random_state)]
    #[kani::unwind(5)]
    fn hydrate_run_frame_from_events_precond_empty() {
        let events: Vec<JournalEvent> = Vec::new();
        let run_id: RunId = kani::any();

        let result = hydrate_run_frame_from_events(&events, run_id);

        kani::assert(
            result.is_err(),
            "hydrate_run_frame_from_events must return Err on empty events",
        );
    }

    // Kani #5101. Fixed keys do not establish any iteration-order property.
    #[kani::proof]
    #[kani::stub(std::hash::RandomState::new, fixed_random_state)]
    #[kani::unwind(5)]
    fn hydrate_run_frame_from_events_non_idempotent() {
        let run_id = RunId::new(1);
        let action_id = vb_core::ActionId::new(1);
        let step = StepIdx::new(0);
        let seq = EventSeq::new(1);

        let events = vec![
            JournalEvent::RunAccepted {
                run: run_id,
                seq: seq,
                workflow: WorkflowDigest::from_bytes([1u8; 32]),
            },
            JournalEvent::StepStarted {
                run: run_id,
                seq: EventSeq::new(2),
                step: step,
                attempt: 1u16,
            },
            JournalEvent::ActionScheduled {
                run: run_id,
                seq: EventSeq::new(3),
                step: step,
                action: action_id,
                attempt: 1u16,
            },
            JournalEvent::ActionScheduled {
                run: run_id,
                seq: EventSeq::new(4),
                step: step,
                action: action_id,
                attempt: 1u16,
            },
        ];

        let result = hydrate_run_frame_from_events(&events, run_id);

        kani::assert(
            result.is_err(),
            "hydrate_run_frame_from_events must return Err for duplicate action events",
        );
    }

    // Kani #5101. Fixed keys do not establish any iteration-order property.
    #[kani::proof]
    #[kani::stub(std::hash::RandomState::new, fixed_random_state)]
    #[kani::unwind(5)]
    fn hydrate_run_frame_postcond_ok() {
        let run_id = RunId::new(1);
        let seq = EventSeq::new(1);

        let snapshot = VbRunSnapshot {
            run: run_id,
            seq,
            workflow: WorkflowDigest::from_bytes([1u8; 32]),
            slots: Vec::new(),
            taint: Vec::new(),
        };

        let tail_events = vec![
            JournalEvent::RunAccepted {
                run: run_id,
                seq: EventSeq::new(2),
                workflow: WorkflowDigest::from_bytes([1u8; 32]),
            },
            JournalEvent::StepStarted {
                run: run_id,
                seq: EventSeq::new(3),
                step: StepIdx::new(0),
                attempt: 1u16,
            },
        ];

        let result = hydrate_run_frame(&snapshot, &tail_events, run_id);

        assert!(matches!(result, Ok(frame) if frame.run_id() == run_id && frame.step_count() == 1));
    }
}

#[cfg(not(kani))]
mod not_kani {}
