use crate::JournalEvent;
use vb_core::{CompiledWorkflow, StepIdx, workflow::first_success_fallback};

/// Lane execution emits a start and failure together. Bind both to this
/// invocation so re-entry, stale failures and successful lanes cannot jump.
pub(super) fn allows(
    plan: &CompiledWorkflow,
    previous: StepIdx,
    prefix: &[JournalEvent],
    event: &JournalEvent,
) -> bool {
    let [
        ..,
        started @ JournalEvent::StepStarted { step, .. },
        failed @ JournalEvent::StepFailed { step: source, .. },
    ] = prefix
    else {
        return false;
    };
    let JournalEvent::StepStarted { step: next, .. } = event else {
        return false;
    };
    *step == previous
        && *source == previous
        && started.run_id() == event.run_id()
        && failed.run_id() == event.run_id()
        && started.attempt() == event.attempt()
        && failed.attempt() == event.attempt()
        && first_success_fallback(plan, previous) == Some(*next)
}
