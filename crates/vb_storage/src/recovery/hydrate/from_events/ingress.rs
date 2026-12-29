#![forbid(unsafe_code)]

use super::{JournalEvent, RecoveryError, RecoveryResult, RunId};

pub fn hydrate_run_frame_from_events(
    events: &[JournalEvent],
    run_id: RunId,
) -> RecoveryResult<vb_core::RunFrame> {
    if events.is_empty() {
        return Err(RecoveryError::NoRecoveryData { run: run_id });
    }

    super::hydrate_nonempty(events, run_id)
}
