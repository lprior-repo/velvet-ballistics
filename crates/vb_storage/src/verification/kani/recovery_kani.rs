#![forbid(unsafe_code)]

#[cfg(kani)]
mod kani_harnesses {
    use crate::recovery::RecoveryError;
    use crate::recovery::hydrate::{
        hydrate_run_frame_from_events, hydrate_snapshot_tail_run_matches,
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
        let events: Vec<JournalEvent> = Vec::new();
        let run_id: RunId = kani::any();

        let result = hydrate_run_frame_from_events(&events, run_id);

        kani::assert(
            result.is_err(),
            "hydrate_run_frame_from_events must return Err on empty events",
        );
    }

    // Replay records unresolved schedules both in the list and as unsupported
    // evidence. Test each source independently, even if they disagree.
    #[kani::proof]
    #[kani::unwind(3)]
    fn hydrate_run_frame_from_events_non_idempotent() {
        use crate::recovery::{
            RecoveredPendingAction, RecoveryFrameSeed, RecoveryRuntimeSummary,
            UnsupportedRecoveryState,
        };
        let flagged: bool = kani::any();
        let listed: bool = kani::any();
        let mut pending_actions = Vec::new();
        if listed {
            pending_actions.push(RecoveredPendingAction {
                action: vb_core::ActionId::new(kani::any()),
                step: StepIdx::new(kani::any()),
            });
        }
        let seed = RecoveryFrameSeed {
            summary: RecoveryRuntimeSummary {
                run: RunId::new(kani::any()),
                first_seq: EventSeq::new(1),
                last_seq: EventSeq::new(4),
                workflow: None,
                steps_started: 1,
                steps_succeeded: 0,
                actions_scheduled: 2,
                actions_resolved: 0,
                suspensions: 0,
                slots_written: 0,
                terminal: None,
            },
            first_step: StepIdx::ZERO,
            step_count: 1,
            slot_count: 0,
            pc: StepIdx::ZERO,
            steps: Vec::new(),
            slots: Vec::new(),
            pending_actions,
            unsupported: if flagged {
                UnsupportedRecoveryState::pending_actions_unsupported()
            } else {
                UnsupportedRecoveryState::SUPPORTED
            },
        };
        let refusal = seed.cannot_resume_state();
        kani::cover!(listed && !flagged, "list only");
        kani::cover!(!listed && flagged, "flag only");
        assert!(refusal.pending_actions == (listed || flagged));
        if listed || flagged {
            assert!(!refusal.is_resumable());
        }
    }

    // Constructor used by hydrate_run_frame after dimensions are known.
    // The native fixture exercises the full snapshot and tail path.
    #[kani::proof]
    #[kani::unwind(5)]
    fn hydrate_run_frame_postcond_ok() {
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
