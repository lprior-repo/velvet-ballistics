#![forbid(unsafe_code)]

use crate::errors::EngineError;
use crate::frame::RunFrame;
use crate::ids::{ExprIdx, RunId, SlotIdx, StepIdx};
use crate::value::{SlotValue, Taint};
use crate::value_store::ValueStore;
use crate::workflow::{CompiledNode, CompiledWorkflow};

pub mod choose;
pub mod step;
mod suspension;

pub use step::{ReplayAction, SuspensionKind};
pub use suspension::ReplaySuspensionOutcome;

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReplayError {
    StepNotFound {
        step: StepIdx,
    },
    NonDeterministicStep {
        step: StepIdx,
        kind: SuspensionKind,
    },
    SlotNotAvailable {
        slot: SlotIdx,
    },
    ExpressionEvalFailed {
        step: StepIdx,
    },
    Internal {
        reason: &'static str,
    },
    IterationLimitExceeded {
        resource: &'static str,
    },
    /// An engine failure with no replay meaning of its own.
    Engine(EngineError),
}

fn engine_to_replay_err(e: EngineError) -> ReplayError {
    match e {
        EngineError::InvalidProgramCounter { step } => ReplayError::StepNotFound { step },
        EngineError::SlotOutOfBounds { slot } => ReplayError::SlotNotAvailable { slot },
        EngineError::SlotUninitialized { slot } => ReplayError::SlotNotAvailable { slot },
        EngineError::IterationLimitExceeded { resource } => {
            ReplayError::IterationLimitExceeded { resource }
        }
        other => ReplayError::Engine(other),
    }
}

pub struct ReplayEngine<'a> {
    plan: &'a CompiledWorkflow,
    retry_limit: u16,
}

impl<'a> ReplayEngine<'a> {
    pub fn new(plan: &'a CompiledWorkflow) -> Self {
        Self {
            plan,
            retry_limit: crate::limits::NO_RETRY_ATTEMPTS,
        }
    }

    /// Use the original driver's max_attempts instead of the shard's NEVER policy.
    #[must_use]
    pub fn with_retry_limit(mut self, max_attempts: u16) -> Self {
        self.retry_limit = max_attempts;
        self
    }

    pub fn replay_frame_up_to(
        &self,
        target_step: StepIdx,
        store: &mut ValueStore,
    ) -> Result<RunFrame, ReplayError> {
        self.ensure_step_exists(target_step)?;
        let run = self.new_replay_frame()?;
        self.replay_until(target_step, store, run, ReplayTargetMode::Before, |_| None)
    }

    /// Derive slots through a durable success boundary. At a suspension on the
    /// target itself, stop before it; the caller can merge the target's writes.
    /// To pass an earlier suspension, the caller must supply its verified
    /// journal outcome. Replay never dispatches actions or starts timers.
    /// The caller verifies the initial slots.
    /// The store must resolve any handles used by the compiled plan or inputs.
    ///
    /// # Errors
    /// Returns a replay error for invalid slots or a divergent execution path.
    pub fn replay_frame_at_boundary_with_inputs(
        &self,
        target_step: StepIdx,
        store: &mut ValueStore,
        inputs: &[(SlotIdx, SlotValue, Taint)],
        outcome: impl FnMut(&CompiledNode) -> Option<ReplaySuspensionOutcome>,
    ) -> Result<RunFrame, ReplayError> {
        self.ensure_step_exists(target_step)?;
        let mut run = self.new_replay_frame()?;
        inputs.iter().try_for_each(|&(slot, value, taint)| {
            run.write_slot_with_taint(slot, value, taint)
                .map_err(engine_to_replay_err)
        })?;
        self.replay_until(target_step, store, run, ReplayTargetMode::Boundary, outcome)
    }

    fn ensure_step_exists(&self, step: StepIdx) -> Result<(), ReplayError> {
        self.plan
            .node(step)
            .map(|_| ())
            .ok_or(ReplayError::StepNotFound { step })
    }

    fn new_replay_frame(&self) -> Result<RunFrame, ReplayError> {
        RunFrame::new(
            RunId::new(0),
            self.plan.entry(),
            self.plan.node_count(),
            self.plan.slot_count(),
        )
        .map_err(engine_to_replay_err)
    }

    fn replay_until(
        &self,
        target_step: StepIdx,
        store: &mut ValueStore,
        run: RunFrame,
        mode: ReplayTargetMode,
        mut outcome: impl FnMut(&CompiledNode) -> Option<ReplaySuspensionOutcome>,
    ) -> Result<RunFrame, ReplayError> {
        let collect_states = step::ReplayCollectStates::new().with_retry_limit(self.retry_limit);
        std::iter::successors(Some(self.plan.entry()), |step| Some(*step))
            .take(replay_step_budget_len())
            .try_fold(
                (run, self.plan.entry(), collect_states),
                |(mut frame, current, mut states), _| {
                    if mode == ReplayTargetMode::Before && current == target_step {
                        return Err(ReplayFoldStop::Done(frame));
                    }
                    let next = self.replay_one(current, &mut frame, store, &mut states, |node| {
                        if current == target_step {
                            None
                        } else {
                            outcome(node)
                        }
                    });
                    match next {
                        Ok(Some(step)) if current != target_step => Ok((frame, step, states)),
                        Ok(None)
                            if mode == ReplayTargetMode::Boundary && current != target_step =>
                        {
                            Err(ReplayFoldStop::Error(ReplayError::Internal {
                                reason: "replay finished before the journaled success boundary",
                            }))
                        }
                        Ok(_) => Err(ReplayFoldStop::Done(frame)),
                        Err(ReplayError::NonDeterministicStep { step, .. })
                            if mode == ReplayTargetMode::Boundary
                                && current == target_step
                                && step == target_step =>
                        {
                            Err(ReplayFoldStop::Done(frame))
                        }
                        Err(error) => Err(ReplayFoldStop::Error(error)),
                    }
                },
            )
            .map_or_else(ReplayFoldStop::into_result, |_| {
                Err(ReplayError::Internal {
                    reason: "replay step budget exhausted",
                })
            })
    }

    fn replay_one(
        &self,
        current: StepIdx,
        run: &mut RunFrame,
        store: &mut ValueStore,
        collect_states: &mut step::ReplayCollectStates,
        outcome: impl FnOnce(&CompiledNode) -> Option<ReplaySuspensionOutcome>,
    ) -> Result<Option<StepIdx>, ReplayError> {
        let node = self
            .plan
            .node(current)
            .ok_or(ReplayError::StepNotFound { step: current })?;
        match step::replay_step_with_collect(node, run, store, self.plan, collect_states)? {
            step::ReplayAction::Continue(next) => {
                record_together_progress(node, run)?;
                Ok(Some(next))
            }
            step::ReplayAction::Finished => Ok(None),
            step::ReplayAction::Suspended { step, kind } => match outcome(node) {
                Some(outcome) => suspension::apply(self.plan, node, run, kind, outcome).map(Some),
                None => Err(ReplayError::NonDeterministicStep { step, kind }),
            },
        }
    }
}

// Unlike trace replay, summary replay has no subsequent StepSucceeded row.
// Scope abandonment needs both ends of each active group, not just the PC.
fn record_together_progress(node: &CompiledNode, run: &mut RunFrame) -> Result<(), ReplayError> {
    use crate::workflow::CompiledNodeKind as K;
    if !matches!(node.kind, K::TogetherStart { .. } | K::TogetherJoin { .. }) {
        return Ok(());
    }
    // A routed failure also returns Continue, but acquired no new scope.
    if run.step_state(node.id).map_err(engine_to_replay_err)? == crate::StepState::Failed {
        return Ok(());
    }
    if let K::TogetherStart { join, .. } = node.kind {
        // A loop may enter the same group again after a successful join.
        run.mark_pending(join).map_err(engine_to_replay_err)?;
    }
    run.mark_succeeded(node.id).map_err(engine_to_replay_err)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReplayTargetMode {
    Before,
    Boundary,
}

enum ReplayFoldStop {
    Done(RunFrame),
    Error(ReplayError),
}

impl ReplayFoldStop {
    fn into_result(self) -> Result<RunFrame, ReplayError> {
        match self {
            Self::Done(frame) => Ok(frame),
            Self::Error(error) => Err(error),
        }
    }
}

fn replay_step_budget_len() -> usize {
    match usize::try_from(crate::limits::MAX_STEP_BUDGET) {
        Ok(value) => value,
        Err(_) => usize::MAX,
    }
}

pub(crate) fn eval_expr_for_replay(
    plan: &CompiledWorkflow,
    run: &RunFrame,
    store: &mut ValueStore,
    expr: ExprIdx,
) -> Result<(SlotValue, Taint), ReplayError> {
    if plan.expression(expr).is_none() {
        return Err(ReplayError::Internal {
            reason: "expression out of bounds",
        });
    }
    crate::engine::eval_expr_with_store(plan, run, store, expr).map_err(|error| {
        if crate::engine::is_ordinary_expression_failure(&error) {
            ReplayError::ExpressionEvalFailed { step: run.pc() }
        } else {
            engine_to_replay_err(error)
        }
    })
}

pub use step::replay_step;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(any(kani, test))]
#[path = "../verification/kani/replay_kani_harnesses.rs"]
mod kani_harnesses;
