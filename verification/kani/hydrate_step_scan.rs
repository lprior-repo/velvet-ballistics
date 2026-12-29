//! Compiled by check-kani-hydrate-step-scan.sh. Both modes include the exact
//! production scan. Native tests use the original event and recovery types.
#![forbid(unsafe_code)]

#[cfg(not(kani))]
use vb_core::{RunId, StepIdx, WorkflowDigest};
#[cfg(not(kani))]
use vb_storage::{EventSeq, JournalEvent, recovery};

#[cfg(kani)]
include!("scan_types.rs");

use recovery::types::{RecoveryError, RecoveryResult, RunSnapshot};
mod dimensions;
mod snapshot {
    use super::*;
    include!("scan.rs");
}

fn check(run: RunId, steps: &[u16; 2]) {
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow: WorkflowDigest::from_bytes([0; 32]),
        slots: Vec::new(),
        taint: Vec::new(),
    };
    let start = |seq, step| JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(step),
        attempt: 1,
    };
    let events = [start(2, steps[0]), start(3, steps[1])];
    for len in 1..=2 {
        let result =
            snapshot::derive_dimensions_from_snapshot_and_tail(&snapshot, &events[..len], run, &[]);
        let a = steps[0];
        let b = steps[len - 1];
        if a == u16::MAX || b == u16::MAX {
            assert!(
                matches!(result, Err(RecoveryError::FrameDimensionOverflow { run: r }) if r == run)
            );
        } else {
            let Ok((count, slots, first)) = result else {
                panic!("unexpected scan failure")
            };
            let (lo, hi) = if a < b { (a, b) } else { (b, a) };
            assert_eq!(u32::from(count), u32::from(hi) + 1);
            assert_eq!(slots, 0);
            assert_eq!(first.get(), lo);
        }
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(3)]
fn hydrate_step_started_scan() {
    check(RunId::new(kani::any()), &kani::any::<[u16; 2]>());
}

#[cfg(all(test, not(kani)))]
#[test]
fn original_step_started_scan() {
    for pair in [[4, 2], [0, 65534], [65535, 1], [7, 65535], [9, 9]] {
        check(RunId::new(83), &pair);
    }
}
