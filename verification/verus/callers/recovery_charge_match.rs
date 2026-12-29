const CALLS: [&str; 2] = ["recovery_charge_match::same_charge", "recovery_charge_match::exits_group"];

#[path = "crates/vb_runtime/src/recovery/full/frame_counters.rs"]
mod frame_counters {
impl RecoveredFrameCounters {
    pub(crate) fn matches_checkpoint(self, frame: &vb_core::frame::RunFrameCheckpointV1) -> bool {
        recovery_charge_match::same_charge(
            self.executed,
            self.parallel_in_flight,
            self.max_parallel_in_flight,
            frame.executed,
            frame.parallel_in_flight,
            frame.max_parallel_in_flight,
        )
    }
}
impl OpenGroup {
    /// Mirrors the engine: a failure inside the group leaves it when its handler
    /// lies outside.
    fn is_abandoned_by(&self, failed: StepIdx, handler: StepIdx) -> bool {
        recovery_charge_match::exits_group(
            self.start.get(),
            self.join.get(),
            failed.get(),
            handler.get(),
        )
    }
}
}
