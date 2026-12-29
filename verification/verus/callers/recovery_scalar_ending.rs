const CALLS: [&str; 2] = ["scalar_ending::missing_origin", "scalar_ending::decide"];

#[path = "crates/vb_storage/src/recovery/complete_scalar/driver.rs"]
mod driver {
impl Driver<'_> {
    fn validate_final_state(&self, mode: TraceReplayMode) -> RecoveryResult<()> {
        use scalar_ending::Ending;
        if scalar_ending::missing_origin(self.budgeted_admission, self.origin_seen) {
            return Err(invalid(self.frame.pc(), "budget origin missing"));
        }
        let active = self.active.is_some();
        let reason = match scalar_ending::decide(
            active,
            active && self.pending_boundary(),
            mode == TraceReplayMode::Scalar,
            self.frame.parallel_in_flight(),
            self.finished,
            self.terminal,
        ) {
            Ending::Incomplete => "incomplete step receipt",
            Ending::Parallel => "unknown scalar parallel reservations",
            Ending::NoTerminal => "terminal receipt missing",
            Ending::Valid => return Ok(()),
        };
        Err(invalid(self.frame.pc(), reason))
    }
}
}
