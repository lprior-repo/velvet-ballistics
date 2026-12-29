#![forbid(unsafe_code)]

// Observe the actual private checks without exposing violation types.
use super::preconditions as inputs;
use crate::EventSeq;
use inputs::SnapshotRecoveryInputViolation;
use vb_core::RunId;

pub fn owner(
    stored: RunId,
    seq: EventSeq,
    requested: RunId,
) -> Result<(), Option<(RunId, RunId, EventSeq)>> {
    inputs::validate_snapshot_metadata(stored, seq, requested).map_err(|problem| match problem {
        SnapshotRecoveryInputViolation::SnapshotRunMismatch {
            expected_run,
            snapshot_run,
            snapshot_seq,
        } => Some((expected_run, snapshot_run, snapshot_seq)),
        _ => None,
    })
}

pub fn evidence(
    tail_empty: bool,
    slots_empty: bool,
    taint_empty: bool,
    requested: RunId,
) -> Result<(), Option<RunId>> {
    inputs::validate_recovery_data_present(tail_empty, slots_empty, taint_empty, requested).map_err(
        |problem| match problem {
            SnapshotRecoveryInputViolation::NoRecoveryData { run } => Some(run),
            _ => None,
        },
    )
}

use vb_core::StepIdx;
// Replay records unresolved schedules both in the list and as unsupported
// evidence. Test each source independently, even if they disagree.
#[kani::proof]
#[kani::unwind(3)]
fn pending_seed_flag_or_list() {
    use crate::recovery::{
        RecoveredPendingAction, RecoveryFrameSeed, RecoveryRuntimeSummary, UnsupportedRecoveryState,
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
