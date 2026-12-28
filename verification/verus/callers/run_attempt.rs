const CALLS: [&str; 5] = ["run_attempt_kernel::start", "run_attempt_kernel::fail", "run_attempt_kernel::grant", "run_attempt_kernel::rewound", "run_attempt_kernel::rewound_charge"];

#[path = "crates/vb_storage/src/recovery/complete_scalar/driver/rewind.rs"]
mod rewind {
impl Driver<'_> {
    pub(super) fn start_attempt(&mut self, step: StepIdx, attempt: u16) -> RecoveryResult<()> {
        self.attempt = start(self.attempt, attempt)
            .ok_or_else(|| invalid(step, "step start lacks run attempt authority"))?;
        Ok(())
    }

    pub(super) fn fail_attempt(&mut self, attempt: u16) -> RecoveryResult<()> {
        self.attempt = fail(self.attempt, attempt)
            .ok_or_else(|| invalid(self.frame.pc(), "run failure differs from its attempt"))?;
        self.terminal = true;
        Ok(())
    }

    pub(super) fn rewind(
        &mut self,
        attempt: u16,
        step: StepIdx,
        last_row: bool,
    ) -> RecoveryResult<()> {
        let Some((point, later)) = self.rewind_points.split_first() else {
            return if last_row {
                Ok(())
            } else {
                Err(invalid(step, "retry checkpoint state missing"))
            };
        };
        let mut frame = rewound_frame(&self.frame, step)?;
        frame.executed = rewound_charge(frame.executed, self.expired_ask == Some(step));
        let proven = point.attempt == attempt && point.step == step && self.promised(point, &frame);
        self.attempt = grant(self.attempt, attempt, self.in_flight(), proven)
            .ok_or_else(|| invalid(step, "retry checkpoint differs from the replayed run"))?;
        self.frame = RunFrame::from_checkpoint_v1(frame)
            .map_err(|_| invalid(step, "retry checkpoint frame is invalid"))?;
        self.rewind_points = later;
        self.clear_attempt();
        Ok(())
    }

    fn promised(&self, point: &RetryRewindPoint, frame: &RunFrameCheckpointV1) -> bool {
        point.frame == *frame
            && point.store == self.store.checkpoint_v1()
            && point.action_attempts == self.issued_action_attempts
    }

    fn in_flight(&self) -> bool {
        self.active.is_some()
            || self.action.is_some()
            || self.waiting.is_some()
            || self.ask.is_some()
            || self.retry_ticket.is_some()
    }

}
}

#[path = "crates/vb_storage/src/recovery/complete_scalar/driver/rewind.rs"]
mod rewind {
fn rewound_frame(frame: &RunFrame, retried: StepIdx) -> RecoveryResult<RunFrameCheckpointV1> {
    let mut frame = frame.checkpoint_v1();
    for (index, state) in frame.states.iter_mut().enumerate() {
        let failed = *state == CheckpointStepState::Failed;
        match rewound(index == retried.as_usize(), failed) {
            Rewound::Keep => {}
            Rewound::Reopen => *state = CheckpointStepState::Pending,
            Rewound::Refuse => return Err(invalid(retried, "retried step did not fail")),
        }
    }
    frame.pc = retried;
    Ok(frame)
}

}
