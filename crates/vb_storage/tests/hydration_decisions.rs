#![forbid(unsafe_code)]

use vb_core::{ActionId, RunId, StepIdx, WorkflowDigest};
use vb_storage::recovery::{RecoveryError, hydrate_run_frame, hydrate_run_frame_from_events};
use vb_storage::{EventSeq, JournalEvent, RunSnapshot};

fn started(run: RunId, seq: u64, step: StepIdx) -> JournalEvent {
    JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step,
        attempt: 1,
    }
}

#[test]
fn unresolved_schedule_blocks_event_only_recovery_even_when_repeated() {
    let run = RunId::new(1);
    let step = StepIdx::ZERO;
    let mut events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(1),
            workflow: WorkflowDigest::from_bytes([1; 32]),
        },
        started(run, 2, step),
    ];
    for seq in [3, 4] {
        events.push(JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(seq),
            step,
            action: ActionId::new(1),
            attempt: 1,
        });
        assert!(matches!(
            hydrate_run_frame_from_events(&events, run),
            Err(RecoveryError::UnsupportedFrameSeed { run: actual, reason })
                if actual == run && reason == "pending_actions"
        ));
    }
}

#[test]
fn snapshot_tail_keeps_run_and_derives_step_count_or_exact_overflow() {
    for run in [RunId::new(1), RunId::new(u64::MAX)] {
        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(1),
            workflow: WorkflowDigest::from_bytes([1; 32]),
            slots: Vec::new(),
            taint: Vec::new(),
        };
        for index in [0, 1, 2, u16::MAX - 1, u16::MAX] {
            let events = [
                JournalEvent::RunAccepted {
                    run,
                    seq: EventSeq::new(2),
                    workflow: snapshot.workflow,
                },
                started(run, 3, StepIdx::new(index)),
            ];
            let result = hydrate_run_frame(&snapshot, &events, run);
            match index.checked_add(1) {
                Some(count) => assert!(matches!(result, Ok(frame)
                    if frame.run_id() == run && frame.step_count() == count)),
                None => assert!(matches!(result,
                    Err(RecoveryError::FrameDimensionOverflow { run: actual }) if actual == run)),
            }
        }
    }
}

#[test]
fn snapshot_rejects_trailing_bytes_in_either_column() {
    let run = RunId::new(7);
    let seq = EventSeq::new(42);
    for suffix in [0, 1, 255] {
        for (slots, taint) in [(vec![0, suffix], vec![0]), (vec![0], vec![0, suffix])] {
            let snapshot = RunSnapshot {
                run,
                seq,
                workflow: WorkflowDigest::from_bytes([1; 32]),
                slots,
                taint,
            };
            assert!(matches!(
                hydrate_run_frame(&snapshot, &[], run),
                Err(RecoveryError::CorruptSnapshot { run: owner, seq: at })
                    if owner == run && at == seq
            ));
        }
    }
}
