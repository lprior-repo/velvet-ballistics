#![forbid(unsafe_code)]

use vb_core::{CompiledNode, CompiledNodeKind as K, CompiledWorkflow, SlotValue, StepIdx};

/// A handler alone does not decide anything: what matters is whether this history
/// took a failure route that the replay cannot take by itself.
pub(super) fn supports(node: &CompiledNode) -> bool {
    node.routing.error.handler().is_some() || node.routing.error.error_slot().is_none()
}

/// The replay reproduces the failure of an expression, an action or a suspension.
/// Any other step that failed leaves the history to the summary.
pub(super) fn replays_every_failure(
    events: &[crate::JournalEvent],
    plan: &CompiledWorkflow,
) -> bool {
    events.iter().all(|event| match event {
        crate::JournalEvent::StepFailed { step, .. } => plan.node(*step).is_some_and(|node| {
            matches!(
                node.kind,
                K::EvalExpr { .. }
                    | K::Do { .. }
                    | K::Ask { .. }
                    | K::WaitUntil { .. }
                    | K::WaitEvent { .. }
            )
        }),
        _ => true,
    })
}

pub(super) fn has_computed_composites(plan: &CompiledWorkflow) -> bool {
    (0..plan.node_count()).any(|raw| {
        plan.node(StepIdx::new(raw)).is_some_and(|node| {
            node.output.slot().is_some()
                && matches!(node.kind, K::BuildList { .. } | K::BuildObject { .. })
        })
    })
}

pub(super) fn has_selected_immediate_retry(
    events: &[crate::JournalEvent],
    plan: &CompiledWorkflow,
) -> bool {
    if super::eligibility(plan) != Some(false)
        || matches!(
            events
                .iter()
                .rev()
                .find(|event| !matches!(event, crate::JournalEvent::RunResumed { .. })),
            Some(crate::JournalEvent::ActionFailedEvent { .. })
        )
    {
        return false;
    }
    events.iter().any(|event| match event {
        crate::JournalEvent::ActionScheduledTicket { ticket, .. } if ticket.attempt > 1 => {
            plan.node(ticket.step).is_some_and(|node| {
                matches!(node.kind, K::Do { .. })
                    && node.retry.is_some_and(|policy| policy.delay_ms == 0)
            })
        }
        _ => false,
    })
}

pub(super) fn retained_roots_need_checkpoint(
    plan: &CompiledWorkflow,
    roots: &[(vb_core::SlotIdx, SlotValue, vb_core::Taint)],
) -> bool {
    roots.iter().any(|(_, value, _)| match value {
        SlotValue::List(_) | SlotValue::Object(_) | SlotValue::Blob(_) => true,
        SlotValue::Symbol(symbol) => plan
            .source_metadata()
            .and_then(|metadata| metadata.symbol(*symbol))
            .is_none(),
        SlotValue::Null | SlotValue::Bool(_) | SlotValue::I64(_) | SlotValue::F64(_) => false,
        _ => true,
    })
}
