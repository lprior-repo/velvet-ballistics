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

    // A single observed step realizes every possible maximum step index.
    #[kani::proof]
    #[kani::unwind(2)]
    fn hydrate_run_frame_overflow_dimension() {
        let arbitrary_snapshot: ArbitraryRunSnapshot = kani::any();
        let snapshot = arbitrary_snapshot.to_vb_snapshot();
        let run = snapshot.run;
        let step: StepIdx = kani::any();
        let event = JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(2),
            step,
            attempt: 1,
        };
        match derive_dimensions_from_snapshot_and_tail(&snapshot, &[event], run, &[]) {
            Ok((count, slots, first)) => {
                assert_eq!(u32::from(count), u32::from(step.get()) + 1);
                assert_eq!(slots, 0);
                assert_eq!(first, step);
            }
            Err(RecoveryError::FrameDimensionOverflow { run: actual }) => {
                assert_eq!(actual, run);
                assert_eq!(step.get(), u16::MAX);
            }
            Err(_) => panic!("unexpected dimension error"),
        }
    }

    // Kani #5101. Fixed keys do not establish any iteration-order property.
    #[kani::proof]
    #[kani::stub(std::hash::RandomState::new, fixed_random_state)]
    #[kani::unwind(5)]
    fn hydrate_run_frame_from_events_precond_empty() {
        include!("empty_events.rs");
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

    // Isolate the constructor used after hydration derives the dimensions.
    // Unlike the full caller above, the initial PC can be nonzero.
    #[kani::proof]
    #[kani::unwind(5)]
    fn hydrate_frame_last_pc_zero_slots() {
        let run = RunId::new(kani::any());
        let steps = 1 + kani::any::<u16>() % 3;
        let first = StepIdx::new(steps - 1);
        let result = vb_core::RunFrame::new(run, first, steps, 0);
        let Ok(frame) = result else {
            panic!("valid hydration dimensions rejected");
        };
        kani::cover!(steps == 1, "single step");
        kani::cover!(steps == 3, "last valid pc");
        assert!(frame.run_id() == run && frame.step_count() == steps);
        assert!(frame.pc() == first && frame.slot_count() == 0);
        std::mem::forget(frame);
    }
}

#[cfg(not(kani))]
mod not_kani {}

#[path = "recovery_boundaries.rs"]
mod recovery_boundaries;
