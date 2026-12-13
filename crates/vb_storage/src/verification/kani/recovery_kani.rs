#![forbid(unsafe_code)]

#[cfg(kani)]
mod kani_harnesses {
    use crate::recovery::hydrate::{hydrate_run_frame, hydrate_run_frame_from_events};
    use crate::recovery::types::RunSnapshot as VbRunSnapshot;
    use crate::{EventSeq, JournalEvent};
    use vb_core::{RunId, StepIdx, WorkflowDigest};

    #[derive(kani::Arbitrary)]
    struct ArbitraryRunSnapshot {
        run_id: u64,
        seq_no: u64,
        workflow_digest: [u8; 32],
        slots_len: usize,
        taint_len: usize,
    }

    impl ArbitraryRunSnapshot {
        fn to_vb_snapshot(&self) -> VbRunSnapshot {
            VbRunSnapshot {
                run: RunId::new(self.run_id),
                seq: EventSeq::new(self.seq_no),
                workflow: WorkflowDigest::from_bytes(self.workflow_digest),
                slots: Vec::with_capacity(self.slots_len),
                taint: Vec::with_capacity(self.taint_len),
            }
        }
    }

    #[kani::proof]
    #[kani::unwind(5)]
    fn hydrate_run_frame_precond_run_id_mismatch() {
        let arbitrary_snapshot: ArbitraryRunSnapshot = kani::any();
        let snapshot = arbitrary_snapshot.to_vb_snapshot();
        let run_id: RunId = kani::any();

        kani::assume(snapshot.run != run_id);

        let tail_event = JournalEvent::RunAccepted {
            run: run_id,
            seq: EventSeq::new(1),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
        };
        let tail_events = vec![tail_event];

        let result = hydrate_run_frame(&snapshot, &tail_events, run_id);

        kani::assert(
            result.is_err(),
            "hydrate_run_frame must return Err when snapshot.run != run_id",
        );
    }

    #[kani::proof]
    #[kani::unwind(5)]
    fn hydrate_run_frame_precond_snapshot_digest_mismatch() {
        let arbitrary_snapshot: ArbitraryRunSnapshot = kani::any();
        let mut snapshot = arbitrary_snapshot.to_vb_snapshot();

        let run_id = snapshot.run;

        snapshot.workflow = WorkflowDigest::from_bytes([1u8; 32]);

        let run_accepted = JournalEvent::RunAccepted {
            run: run_id,
            seq: EventSeq::new(1),
            workflow: WorkflowDigest::from_bytes([2u8; 32]),
        };
        let tail_events = vec![run_accepted];

        let result = hydrate_run_frame(&snapshot, &tail_events, run_id);

        kani::assert(
            result.is_err(),
            "hydrate_run_frame must return Err when snapshot workflow digest differs from RunAccepted event",
        );
    }

    #[kani::proof]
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

        let result = hydrate_run_frame(&snapshot, &tail_events, snapshot_run);

        kani::assert(
            result.is_err(),
            "hydrate_run_frame must return Err when tail events belong to a different run",
        );
    }

    #[kani::proof]
    #[kani::unwind(65536)]
    fn hydrate_run_frame_overflow_dimension() {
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
        let tail_events = vec![run_accepted];

        let result = hydrate_run_frame(&snapshot, &tail_events, run_id);

        kani::assert(
            result.is_ok(),
            "hydrate_run_frame must succeed with valid inputs",
        );
    }

    #[kani::proof]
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

    #[kani::proof]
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

    #[kani::proof]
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

        kani::assert(
            result.is_ok(),
            "hydrate_run_frame must return Ok(frame) for valid matching run_id",
        );
    }
}

#[cfg(not(kani))]
mod not_kani {}
