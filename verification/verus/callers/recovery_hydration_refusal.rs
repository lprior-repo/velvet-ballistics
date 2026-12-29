const CALLS: [&str; 2] = [
    "recovery_hydration_refusal::check_action",
    "recovery_hydration_refusal::check_resume",
];

#[path = "crates/vb_storage/src/recovery/hydrate/accounting.rs"]
mod accounting {
    pub(crate) fn reject_resolved_action(
        tracker: &ActionReplayTracker,
        action: vb_core::ActionId,
        step: vb_core::StepIdx,
    ) -> RecoveryResult<()> {
        super::classify::recovery_hydration_refusal::check_action(
            tracker.is_resolved(action, step),
            action,
            step,
        )
        .map_err(|(action, step)| RecoveryError::NonIdempotentActionBlocked { action, step })
    }
}

#[path = "crates/vb_storage/src/recovery/hydrate/classify.rs"]
mod classify {
    pub(crate) fn reject_if_cannot_resume(
        snapshot: &RunSnapshot,
        tail_events: &[JournalEvent],
        run_id: RunId,
    ) -> RecoveryResult<()> {
        let cannot_resume = classify_snapshot_tail_cannot_resume(snapshot, tail_events);
        recovery_hydration_refusal::check_resume(run_id, cannot_resume).map_err(|(run, state)| {
            RecoveryError::UnsupportedFrameSeed {
                run,
                reason: String::from(state.unsupported_reason()),
            }
        })
    }
}
