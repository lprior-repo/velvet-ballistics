const CALLS: [&str; 2] = ["timer_fire::is_due", "timer_fire::may_act"];

#[path = "crates/vb_runtime/src/shard/fixed_timers.rs"]
mod fixed_timers {
impl AdmittedTimers {
    pub(crate) fn due_peek(&self, now: Instant) -> Option<TimerEntry> {
        self.entries
            .first()
            .copied()
            .flatten()
            .filter(|entry| timer_fire::is_due(entry.deadline.cmp(&now)))
    }
}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/timer_resolution.rs"]
mod timer_resolution {
impl Shard {
    fn validate_timer_authority(
        &self,
        run: RunId,
        generation: u64,
        deadline: std::time::Instant,
        kind: PendingTimerKind,
    ) -> RuntimeResult<TimerFireDisposition> {
        let Some(current_timer) = self.pending_timer_get(run) else {
            return Err(RuntimeError::InvalidTimerFire);
        };
        let now = crate::shard::helpers::timer::monotonic_now();
        if !crate::shard::helpers::timer_fire::may_act(
            current_timer.matches_authority(generation, deadline, kind),
            current_timer.deadline.cmp(&now),
        ) {
            return Err(RuntimeError::InvalidTimerFire);
        }
        let state_ref = self.run_state_get(run).ok_or(RuntimeError::RunNotFound)?;
        if crate::shard::helpers::timer::wait_fire_without_successor(state_ref, current_timer) {
            // Replay refuses a step with no successor, so the due wait must
            // end the run once, durably, instead of staying the shard's head.
            return Ok(TimerFireDisposition::FailWithoutSuccessor);
        }
        crate::shard::helpers::validate_timer_fire(state_ref, current_timer)?;
        Ok(TimerFireDisposition::Fire(current_timer))
    }
}
}
