#![forbid(unsafe_code)]

use crate::recovery::types::{ActionReplayTracker, RecoveryError, RecoveryResult};
use vb_core::{ActionId, StepIdx};

pub(super) fn reject_resolved_summary_action(
    tracker: &ActionReplayTracker,
    action: ActionId,
    step: StepIdx,
) -> RecoveryResult<()> {
    if tracker.is_resolved(action, step) {
        return Err(RecoveryError::NonIdempotentActionBlocked { action, step });
    }
    Ok(())
}
