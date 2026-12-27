#![no_main]
#![forbid(unsafe_code)]

use libfuzzer_sys::fuzz_target;
use vb_core::{RunId, StepIdx, WorkflowDigest};
use vb_storage::recovery::{RecoveryError, recover_raw_runtime_frame_seed_from_events};
use vb_storage::{EventSeq, JournalEvent};

fuzz_target!(|data: &[u8]| {
    let run = RunId::new(1);
    let max_index = max_index_from_data(data);
    let mut events = vec![JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([1; 32]),
    }];
    events.extend(max_index.map(|step| JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(1),
        step: StepIdx::new(step),
        attempt: 1,
    }));
    let result = recover_raw_runtime_frame_seed_from_events(&events).map(|seed| seed.step_count);
    match (max_index, result) {
        (None, Ok(0)) => {}
        (Some(u16::MAX), Err(RecoveryError::FrameDimensionOverflow { run: error_run })) => {
            assert_eq!(error_run, run);
        }
        (Some(index), Ok(count)) => {
            assert_eq!(count, index.saturating_add(1));
        }
        (case, outcome) => {
            let expected_case = matches!(
                (&case, &outcome),
                (None, Ok(0))
                    | (
                        Some(u16::MAX),
                        Err(RecoveryError::FrameDimensionOverflow { .. })
                    )
                    | (Some(_), Ok(_))
            );
            assert!(
                expected_case,
                "dimension count oracle saw unexpected case {case:?} with outcome {outcome:?}"
            );
        }
    }
});

fn max_index_from_data(data: &[u8]) -> Option<u16> {
    match data.first().copied() {
        Some(0) | None => None,
        Some(_) => two_byte_index(data).or_else(|| data.first().copied().map(u16::from)),
    }
}

fn two_byte_index(data: &[u8]) -> Option<u16> {
    let low = data.get(1).copied()?;
    let high = data.get(2).copied()?;
    Some(u16::from_le_bytes([low, high]))
}
