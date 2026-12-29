const CALLS: [&str; 1] = ["recovery_completed_tail::select"];

#[path = "crates/vb_runtime/src/recovery/full/completed_continuation.rs"]
mod completed_continuation {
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
}
