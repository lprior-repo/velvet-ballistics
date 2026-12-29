#![forbid(unsafe_code)]

use super::{Attempt, Driver, OwnedCollectReplaySnapshot, Phase, RetryRewindPoint, replay_driver};
use crate::JournalEvent as E;
use crate::recovery::RecoveryResult;
use crate::recovery::complete_scalar::action_wait::{OpenFailure, ScheduledAction};
use crate::recovery::complete_scalar::{TraceReplayInput, TraceReplayMode, invalid};
use serde::{Deserialize, Serialize};
use vb_core::frame::{RunFrameCheckpointV1, StepState};
use vb_core::replay::step::{ReplayCollectStateSnapshot, ReplayCollectStates};
use vb_core::replay::{ReplayAction, SuspensionKind};
use vb_core::value_store::ValueStoreCheckpointV1;
use vb_core::{
    CompiledNodeKind as K, CompiledWorkflow, RunFrame, RunId, SlotIdx, SlotValue, StepIdx, Taint,
    ValueStore,
};

#[path = "pause.rs"]
mod pause;
use pause::{Loose, Work};

/// The replay of one run, a row at a time. It can stop behind any row, be stored where the
/// run pauses, and go on from there.
#[derive(Clone)]
pub struct RunReplay<'a>(Driver<'a>);

/// A replay that stands at a pause of its run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayImage {
    run: RunId,
    last_seq: u64,
    run_attempt: u16,
    frame: RunFrameCheckpointV1,
    store: ValueStoreCheckpointV1,
    collects: Vec<(SlotIdx, ReplayCollectStateSnapshot)>,
    waits_for: WaitsFor,
    settled_retry_fence: Option<u64>,
    action_attempts: Box<[u16]>,
    action_calls: Box<[u64]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum WaitsFor {
    Nothing,
    Action(ScheduledAction),
    RetryTimer {
        failed: ScheduledAction,
        delay_ms: u64,
    },
    Wait {
        step: StepIdx,
        attempt: u16,
    },
    /// An event without a deadline. It has no schedule of its own.
    Event(StepIdx),
    Question(StepIdx),
}

impl ReplayImage {
    pub const fn last_seq(&self) -> u64 {
        self.last_seq
    }

    pub const fn run(&self) -> RunId {
        self.run
    }
}

impl<'a> RunReplay<'a> {
    pub fn new(
        plan: &'a CompiledWorkflow,
        initial_inputs: &[(SlotIdx, SlotValue, Taint)],
        store_checkpoint: Option<&ValueStoreCheckpointV1>,
        run: RunId,
    ) -> RecoveryResult<Self> {
        let input = TraceReplayInput {
            initial_inputs,
            store_checkpoint,
            rewind_points: &[],
            mode: TraceReplayMode::OwnedArena,
        };
        replay_driver(plan, &input, &[], run).map(Self)
    }

    pub fn push(&mut self, row: &E) -> RecoveryResult<()> {
        self.0.apply_bound_event(row)
    }

    /// Proves the retry checkpoint in the last row, so that its attempt may go on.
    pub fn grant(&mut self, point: &RetryRewindPoint) -> RecoveryResult<()> {
        self.0.grant_checkpoint(point)
    }

    /// The collect states that the rows since the last call wrote.
    pub fn take_collect_snapshots(&mut self) -> Vec<OwnedCollectReplaySnapshot> {
        std::mem::take(&mut self.0.collect_snapshots)
    }

    /// The run as a history that ends here leaves it.
    pub fn finish(&self) -> RecoveryResult<(RunFrame, ValueStore)> {
        let (frame, store, _) = self.0.clone().finish(TraceReplayMode::OwnedArena)?;
        Ok((frame, store))
    }

    /// Whether the last rows are a failure that the next one would decide about. The end of a
    /// journal then says that the action was given up, and a summary says that it runs.
    #[must_use]
    pub fn ends_undecided(&self) -> bool {
        self.0.waits_for().is_none() && self.0.failure.is_some()
    }

    /// Nothing when the rows so far do not end at a pause.
    #[must_use]
    pub fn image(&self) -> Option<ReplayImage> {
        let driver = &self.0;
        let waits_for = driver.waits_for();
        let work = match waits_for {
            Some(WaitsFor::Nothing) => Work::None,
            Some(WaitsFor::RetryTimer { .. }) => Work::RetryTimer,
            Some(_) => Work::Suspended,
            None => Work::HalfDone,
        };
        let over = driver.finished || driver.terminal || driver.expired_ask.is_some();
        let begun = driver.started && driver.attempt.phase == Phase::Open;
        if !pause::may_store(begun, over, work, driver.loose()) {
            return None;
        }
        Some(ReplayImage {
            run: driver.run_id,
            last_seq: driver.previous_seq?,
            run_attempt: driver.attempt.current,
            frame: driver.frame.checkpoint_v1(),
            store: driver.store.checkpoint_v1(),
            collects: driver.collect.snapshots(),
            waits_for: waits_for?,
            settled_retry_fence: driver.settled_retry_fence,
            action_attempts: driver.issued_action_attempts.clone(),
            action_calls: driver.issued_action_calls.clone(),
        })
    }

    /// Goes on from an image. Every part of it must fit the plan.
    pub fn from_image(plan: &'a CompiledWorkflow, image: ReplayImage) -> RecoveryResult<Self> {
        let input = TraceReplayInput {
            initial_inputs: &[],
            store_checkpoint: Some(&image.store),
            rewind_points: &[],
            mode: TraceReplayMode::OwnedArena,
        };
        let mut driver = replay_driver(plan, &input, &[], image.run)?;
        driver.frame = fitting_frame(plan, &image, &driver)?;
        driver.collect = ReplayCollectStates::from_snapshots(image.collects);
        driver.settled_retry_fence = image.settled_retry_fence;
        driver.issued_action_attempts = image.action_attempts;
        driver.issued_action_calls = image.action_calls;
        driver.attempt = Attempt {
            current: image.run_attempt,
            phase: Phase::Open,
        };
        driver.previous_seq = Some(image.last_seq);
        driver.pass_admission();
        driver.wait_for(image.waits_for)?;
        Ok(Self(driver))
    }
}

fn unfit(plan: &CompiledWorkflow) -> crate::recovery::RecoveryError {
    invalid(plan.entry(), "stored replay does not fit the plan")
}

fn fitting_frame(
    plan: &CompiledWorkflow,
    image: &ReplayImage,
    fresh: &Driver<'_>,
) -> RecoveryResult<RunFrame> {
    let frame = &image.frame;
    let steps = usize::from(plan.node_count());
    let fits = frame.run_id == image.run
        && frame.states.len() == steps
        && image.action_attempts.len() == steps
        && image.action_calls.len() == steps
        && frame.slots.len() == usize::from(plan.slot_count())
        && frame.max_parallel_in_flight == fresh.frame.max_parallel_in_flight()
        && frame.executed <= fresh.max_total_steps
        && image.run_attempt > 0;
    if !fits {
        return Err(unfit(plan));
    }
    RunFrame::from_checkpoint_v1(frame.clone()).map_err(|_| unfit(plan))
}

impl Driver<'_> {
    const fn loose(&self) -> Loose {
        Loose {
            outcome_owed: self.owed_outcome.is_some(),
            ticket_chosen: self.retry_ticket.is_some(),
            checkpoint_unproven: self.unproven_checkpoint.is_some(),
            answer_held: self.answer.is_some(),
        }
    }

    /// `None` in the middle of a step or of the decision about a failure.
    fn waits_for(&self) -> Option<WaitsFor> {
        if let Some(failure) = &self.failure {
            let (failed, delay_ms) = failure.open_timer()?;
            return Some(WaitsFor::RetryTimer { failed, delay_ms });
        }
        let Some((step, action)) = self.active else {
            return Some(WaitsFor::Nothing);
        };
        let ReplayAction::Suspended {
            step: suspended,
            kind,
        } = action
        else {
            return None;
        };
        if suspended != step || !self.pending_boundary() {
            return None;
        }
        match kind {
            SuspensionKind::ActionPending => self.action.map(WaitsFor::Action),
            SuspensionKind::AskPending => Some(WaitsFor::Question(step)),
            SuspensionKind::WaitUntil | SuspensionKind::WaitEvent => Some(match self.waiting {
                Some((step, attempt)) => WaitsFor::Wait { step, attempt },
                None => WaitsFor::Event(step),
            }),
            _ => None,
        }
    }

    /// An image stands behind the admission rows, and none of them may follow.
    const fn pass_admission(&mut self) {
        self.accepted = true;
        self.admitted = true;
        self.started = true;
        self.admission_prefix_closed = true;
        self.origin_seen = true;
    }

    fn wait_for(&mut self, waits_for: WaitsFor) -> RecoveryResult<()> {
        match waits_for {
            WaitsFor::Nothing => Ok(()),
            WaitsFor::Action(action) => {
                self.fitting_action(&action, StepState::Running)?;
                self.suspend(action.ticket.step, SuspensionKind::ActionPending);
                self.action = Some(action);
                Ok(())
            }
            WaitsFor::RetryTimer { failed, delay_ms } => {
                self.fitting_action(&failed, StepState::Waiting)?;
                self.failure = Some(OpenFailure::waiting(failed, delay_ms));
                Ok(())
            }
            WaitsFor::Wait { step, attempt } => {
                let kind = self.fitting_wait(step)?;
                self.suspend(step, kind);
                self.waiting = Some((step, attempt));
                Ok(())
            }
            WaitsFor::Event(step) => {
                let kind = self.fitting_wait(step)?;
                self.suspend(step, kind);
                Ok(())
            }
            WaitsFor::Question(step) => {
                self.in_state(step, StepState::Asking)?;
                self.suspend(step, SuspensionKind::AskPending);
                self.ask = Some(self.question(step)?);
                Ok(())
            }
        }
    }

    const fn suspend(&mut self, step: StepIdx, kind: SuspensionKind) {
        self.active = Some((step, ReplayAction::Suspended { step, kind }));
    }

    fn in_state(&self, step: StepIdx, state: StepState) -> RecoveryResult<()> {
        if self.frame.pc() == step && self.frame.step_state(step).ok() == Some(state) {
            Ok(())
        } else {
            Err(unfit(self.plan))
        }
    }

    fn fitting_action(&self, action: &ScheduledAction, state: StepState) -> RecoveryResult<()> {
        let ticket = action.ticket;
        self.in_state(ticket.step, state)?;
        let node = self.plan.node(ticket.step);
        let fits = node.is_some_and(|node| {
            matches!(node.kind, K::Do { action: of, input } if of == ticket.action && input == action.input)
                && node.output.slot() == Some(action.output)
        });
        if fits && ticket.run == self.run_id {
            Ok(())
        } else {
            Err(unfit(self.plan))
        }
    }

    fn fitting_wait(&self, step: StepIdx) -> RecoveryResult<SuspensionKind> {
        self.in_state(step, StepState::Waiting)?;
        match self.plan.node(step).map(|node| &node.kind) {
            Some(K::WaitUntil { .. }) => Ok(SuspensionKind::WaitUntil),
            Some(K::WaitEvent { .. }) => Ok(SuspensionKind::WaitEvent),
            _ => Err(unfit(self.plan)),
        }
    }
}

#[cfg(test)]
#[path = "image_model.rs"]
mod replay_image_model;
