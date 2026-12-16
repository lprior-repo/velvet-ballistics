use crate::frame::RunFrame;
use crate::ids::{SlotIdx, StepIdx};
use crate::value::{SlotValue, Taint};
use crate::workflow::{CompiledNode, CompiledNodeKind as K, CompiledWorkflow, Deadline};

use super::{ReplayError, SuspensionKind, engine_to_replay_err};

/// A resolution authenticated by the caller's journal replay. These are inputs
/// to slot derivation, not requests to dispatch an action or start a timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReplaySuspensionOutcome {
    ActionResult {
        value: SlotValue,
        taint: Taint,
    },
    ActionFailed {
        handler: StepIdx,
    },
    AskAnswered {
        slot: SlotIdx,
        value: SlotValue,
        taint: Taint,
    },
    WaitResolved,
    WaitFailed {
        handler: StepIdx,
    },
}

pub(super) fn apply(
    plan: &CompiledWorkflow,
    node: &CompiledNode,
    frame: &mut RunFrame,
    kind: SuspensionKind,
    outcome: ReplaySuspensionOutcome,
) -> Result<StepIdx, ReplayError> {
    use ReplaySuspensionOutcome as O;
    match (&node.kind, outcome) {
        (K::Do { .. }, O::ActionResult { value, taint }) => {
            super::step::apply_action_result(node, frame, value, taint)
        }
        (K::Do { .. }, O::ActionFailed { handler }) => {
            apply_failure(plan, node, frame, kind, handler)
        }
        (K::WaitEvent { .. } | K::WaitUntil { .. }, O::WaitFailed { handler }) => {
            apply_wait_failure(plan, node, frame, kind, handler)
        }
        (K::Ask { .. }, O::AskAnswered { slot, value, taint })
            if ask_answer_slot(plan, node) == Some(slot) =>
        {
            frame
                .write_slot_with_taint(slot, value, taint)
                .map_err(engine_to_replay_err)?;
            complete_suspension(node, frame)
        }
        (
            K::WaitUntil { .. }
            | K::WaitEvent {
                timeout_slot: Deadline::Slot(_),
                ..
            },
            O::WaitResolved,
        ) => complete_suspension(node, frame),
        _ => Err(ReplayError::NonDeterministicStep {
            step: node.id,
            kind,
        }),
    }
}

fn ask_answer_slot(plan: &CompiledWorkflow, node: &CompiledNode) -> Option<SlotIdx> {
    let K::AskResume { answer } = plan.node(node.routing.next.step()?)?.kind else {
        return None;
    };
    Some(answer)
}

fn complete_suspension(node: &CompiledNode, frame: &mut RunFrame) -> Result<StepIdx, ReplayError> {
    let next = node.routing.next.step().ok_or(ReplayError::Internal {
        reason: "resolved suspension missing successor",
    })?;
    frame
        .mark_succeeded(node.id)
        .map_err(engine_to_replay_err)?;
    frame.set_pc(next).map_err(engine_to_replay_err)?;
    // The live executor charges this step at suspension, not at resolution.
    frame.increment_executed().map_err(engine_to_replay_err)?;
    Ok(next)
}

fn apply_wait_failure(
    plan: &CompiledWorkflow,
    node: &CompiledNode,
    frame: &mut RunFrame,
    kind: SuspensionKind,
    handler: StepIdx,
) -> Result<StepIdx, ReplayError> {
    if node.routing.error.handler() != Some(handler) {
        return Err(ReplayError::NonDeterministicStep {
            step: node.id,
            kind,
        });
    }
    frame.mark_failed(node.id).map_err(engine_to_replay_err)?;
    if let Some(slot) = plan.resolved_error_slot(node) {
        frame
            .write_slot(slot, SlotValue::I64(i64::from(node.id.get())))
            .map_err(engine_to_replay_err)?;
    }
    crate::engine::abandon_together_scopes(plan, frame, node.id, handler)
        .map_err(engine_to_replay_err)?;
    frame.set_pc(handler).map_err(engine_to_replay_err)?;
    // A synchronous step failure is charged when it routes to its handler.
    frame.increment_executed().map_err(engine_to_replay_err)?;
    Ok(handler)
}

fn apply_failure(
    plan: &CompiledWorkflow,
    node: &CompiledNode,
    frame: &mut RunFrame,
    kind: SuspensionKind,
    handler: StepIdx,
) -> Result<StepIdx, ReplayError> {
    let (_, error_slot) = crate::engine::find_error_handler_for_failure(plan, node.id)
        .filter(|(expected, _)| *expected == handler)
        .ok_or(ReplayError::NonDeterministicStep {
            step: node.id,
            kind,
        })?;
    frame.mark_failed(node.id).map_err(engine_to_replay_err)?;
    if let Some(slot) = error_slot {
        frame
            .write_slot_with_taint(slot, SlotValue::I64(i64::from(node.id.get())), Taint::Clean)
            .map_err(engine_to_replay_err)?;
    }
    crate::engine::abandon_together_scopes(plan, frame, node.id, handler)
        .map_err(engine_to_replay_err)?;
    // Live action failure does not charge the Do; the handler charges itself.
    frame.set_pc(handler).map_err(engine_to_replay_err)?;
    Ok(handler)
}
