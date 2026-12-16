#![forbid(unsafe_code)]

use vb_core::StepIdx;
use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow};
use vb_storage::JournalEvent;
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
    if seed.pc != step {
        return;
    }
    let successor = workflow
        .node(step)
        .and_then(|node| node.routing.next.step());
    if let Some(next) = successor {
        mark_succeeded(seed, step);
        seed.pc = next;
    }
}

/// The step whose completion is the last durable row, for the completions
/// that always continue along `routing.next`: an answered ask, a resolved
/// wait and a completed action.
pub(super) fn completed_tail_step(
    events: &[JournalEvent],
    workflow: &CompiledWorkflow,
) -> Option<StepIdx> {
    let kind = |step: StepIdx| workflow.node(step).map(|node| &node.kind);
    match events.last()? {
        JournalEvent::StepSucceeded { step, .. }
            if matches!(kind(*step), Some(CompiledNodeKind::Ask { .. })) =>
        {
            Some(*step)
        }
        JournalEvent::WaitResolvedEvent { step, .. }
            if matches!(kind(*step), Some(CompiledNodeKind::WaitUntil { .. })) =>
        {
            Some(*step)
        }
        JournalEvent::ActionCompletedEnvelope { ticket, .. }
            if matches!(kind(ticket.step), Some(CompiledNodeKind::Do { .. })) =>
        {
            Some(ticket.step)
        }
        _ => None,
    }
}

fn mark_succeeded(seed: &mut RecoveryFrameSeed, step: StepIdx) {
    if let Some(entry) = seed.steps.iter_mut().find(|entry| entry.step == step) {
        entry.state = RecoveredStepState::Succeeded;
    }
}
