#![forbid(unsafe_code)]

#[path = "completed_continuation/recovery_completed_tail.rs"]
mod recovery_completed_tail;

use vb_core::StepIdx;
use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow};
use vb_storage::JournalEvent;
use vb_storage::recovery::complete_scalar::keeps_position;
use vb_storage::recovery::{RecoveredStepState, RecoveryFrameSeed};

/// Summary recovery leaves the program counter on the last step it saw. When
/// the journal ends at that step's durable completion, the batch that starts
/// the next step never committed. Resuming on the finished step would start it
/// again and fail the run, so continue at its unconditional successor.
pub(crate) fn restore_completed_step_continuation(
    seed: &mut RecoveryFrameSeed,
    events: &[JournalEvent],
    workflow: &CompiledWorkflow,
) {
    let Some(step) = completed_tail_step(events, workflow) else {
        return;
    };
    if seed.pc != step
        || !seed
            .steps
            .iter()
            .any(|entry| entry.step == step && entry.state == RecoveredStepState::Succeeded)
    {
        return;
    }
    let successor = workflow
        .node(step)
        .and_then(|node| node.routing.next.step());
    if let Some(next) = successor {
        seed.pc = next;
    }
}

/// The step whose completion is the last durable row that moved the run, for the completions
/// that always continue along `routing.next`: an answered ask, a resolved
/// wait and a completed action.
pub(super) fn completed_tail_step(
    events: &[JournalEvent],
    workflow: &CompiledWorkflow,
) -> Option<StepIdx> {
    use recovery_completed_tail::{Completion, Target};
    let (row, step) = match events.iter().rev().find(|event| !keeps_position(event))? {
        JournalEvent::StepSucceeded { step, .. } => (Completion::Succeeded, *step),
        JournalEvent::WaitResolvedEvent { step, .. } => (Completion::Resolved, *step),
        JournalEvent::ActionCompletedEnvelope { ticket, .. } => (Completion::Envelope, ticket.step),
        _ => return None,
    };
    let target = match &workflow.node(step)?.kind {
        CompiledNodeKind::Ask { .. } => Target::Ask,
        CompiledNodeKind::WaitUntil { .. } => Target::WaitUntil,
        CompiledNodeKind::WaitEvent { timeout_slot, .. } => {
            Target::WaitEvent(matches!(timeout_slot, vb_core::Deadline::Slot(_)))
        }
        CompiledNodeKind::Do { .. } => Target::Do,
        _ => Target::Other,
    };
    recovery_completed_tail::select(row, target, step)
}

#[cfg(test)]
mod tests;
