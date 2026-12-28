#![forbid(unsafe_code)]

use super::{Driver, invalid};
use crate::recovery::RecoveryResult;
use crate::recovery::run_attempt_kernel::{Rewound, fail, grant, rewound, rewound_charge, start};
use vb_core::frame::{CheckpointStepState, RunFrameCheckpointV1};
use vb_core::value_store::ValueStoreCheckpointV1;
use vb_core::{RunFrame, StepIdx};

/// The state a durable retry checkpoint promises to the next run attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetryRewindPoint {
    pub attempt: u16,
    pub step: StepIdx,
    pub frame: RunFrameCheckpointV1,
    pub store: ValueStoreCheckpointV1,
    pub action_attempts: Box<[u16]>,
}

impl Driver<'_> {
    pub(in crate::recovery::complete_scalar) const fn run_attempt(&self) -> u16 {
        self.attempt.current
    }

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

    /// No attempt goes on from a checkpoint that nothing proved.
    pub(super) fn refuse_unproven_checkpoint(&self) -> RecoveryResult<()> {
        match self.unproven_checkpoint {
            Some((_, step)) => Err(invalid(step, "retry checkpoint state missing")),
            None => Ok(()),
        }
    }

    pub(super) fn rewind(&mut self, attempt: u16, step: StepIdx) -> RecoveryResult<()> {
        let Some((point, later)) = self.rewind_points.split_first() else {
            self.unproven_checkpoint = Some((attempt, step));
            return Ok(());
        };
        self.rewind_points = later;
        self.rewind_to(attempt, step, point)
    }

    /// Proves the checkpoint in the last row, so that its attempt may go on from it.
    pub(super) fn grant_checkpoint(&mut self, point: &RetryRewindPoint) -> RecoveryResult<()> {
        match self.unproven_checkpoint.take() {
            Some((attempt, step)) => self.rewind_to(attempt, step, point),
            None => Err(invalid(point.step, "no retry checkpoint to grant")),
        }
    }

    /// Puts the frame back to where the next attempt starts. The checkpoint must
    /// hold exactly the state this history replays to.
    fn rewind_to(
        &mut self,
        attempt: u16,
        step: StepIdx,
        point: &RetryRewindPoint,
    ) -> RecoveryResult<()> {
        let mut frame = rewound_frame(&self.frame, step)?;
        frame.executed = rewound_charge(frame.executed, self.expired_ask == Some(step));
        let proven = point.attempt == attempt && point.step == step && self.promised(point, &frame);
        self.attempt = grant(self.attempt, attempt, self.in_flight(), proven)
            .ok_or_else(|| invalid(step, "retry checkpoint differs from the replayed run"))?;
        self.frame = RunFrame::from_checkpoint_v1(frame)
            .map_err(|_| invalid(step, "retry checkpoint frame is invalid"))?;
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

    fn clear_attempt(&mut self) {
        self.terminal = false;
        self.finished = false;
        self.answered = false;
        self.answer = None;
        self.expired_ask = None;
        self.settled_retry_fence = None;
        self.captures.clear();
    }
}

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
