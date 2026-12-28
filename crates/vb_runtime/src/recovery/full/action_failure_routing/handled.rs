use super::{
    CompiledWorkflow, JournalEvent, RecoveryFrameSeed, SlotIdx, StepIdx, handler_route_for_failure,
    keeps_position, mark_failed, record_error_slot,
};

/// Marks each step whose action failed for good. The summary leaves it running, because only
/// the row behind the failure says that its handler took over and not another attempt.
pub(crate) fn mark_handled_failures(
    seed: &mut RecoveryFrameSeed,
    events: &[JournalEvent],
    workflow: &CompiledWorkflow,
) {
    let mut rest = events;
    while let Some((event, behind)) = rest.split_first() {
        rest = behind;
        let JournalEvent::ActionFailedEvent { step, .. } = event else {
            continue;
        };
        let Some(route) = handler_route_for_failure(workflow, *step) else {
            continue;
        };
        if next_started(behind) != Some(route.handler) || starts(behind, *step) {
            continue;
        }
        mark_failed(seed, *step);
        if let Some(slot) = route.error_slot.filter(|slot| !writes(behind, *slot)) {
            record_error_slot(seed, slot, *step);
        }
    }
}

fn next_started(rows: &[JournalEvent]) -> Option<StepIdx> {
    match rows.iter().find(|row| !keeps_position(row)) {
        Some(JournalEvent::StepStarted { step, .. }) => Some(*step),
        _ => None,
    }
}

fn starts(rows: &[JournalEvent], wanted: StepIdx) -> bool {
    rows.iter()
        .any(|row| matches!(row, JournalEvent::StepStarted { step, .. } if *step == wanted))
}

fn writes(rows: &[JournalEvent], wanted: SlotIdx) -> bool {
    rows.iter().any(|row| match row {
        JournalEvent::SlotWrittenEvent { slot, .. } => *slot == wanted,
        JournalEvent::ActionCompletedEnvelope { output, .. } => *output == wanted,
        _ => false,
    })
}
