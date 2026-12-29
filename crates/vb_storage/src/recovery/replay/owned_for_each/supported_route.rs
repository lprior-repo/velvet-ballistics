#![forbid(unsafe_code)]

#[path = "supported_route/selected_route.rs"]
mod selected_route;

use vb_core::{CompiledNode, CompiledNodeKind as K, CompiledWorkflow, SlotValue, StepIdx};

/// An error slot is only written on the way to a handler.
pub(super) fn supports(node: &CompiledNode) -> bool {
    node.routing.error.handler().is_some() || node.routing.error.error_slot().is_none()
}

/// Whether the engine sent a step of this history to its handler. The summary walks the plan
/// once and forward, so only the replay follows such a history in every plan.
pub(super) fn routed_a_failure(events: &[crate::JournalEvent]) -> bool {
    events
        .iter()
        .any(|event| matches!(event, crate::JournalEvent::StepFailed { .. }))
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
    if !selected_route::selected(super::eligibility(plan)) {
        return false;
    }
    events.iter().any(|event| match event {
        crate::JournalEvent::ActionScheduledTicket { ticket, .. }
            if selected_route::retry(ticket.attempt) =>
        {
            plan.node(ticket.step).is_some_and(|node| {
                selected_route::immediate(
                    matches!(node.kind, K::Do { .. }),
                    node.retry.map(|policy| policy.delay_ms),
                )
            })
        }
        _ => false,
    })
}

pub(super) fn retained_roots_need_checkpoint(
    plan: &CompiledWorkflow,
    roots: &[(vb_core::SlotIdx, SlotValue, vb_core::Taint)],
) -> bool {
    use selected_route::Root;
    roots.iter().any(|(_, value, _)| {
        selected_route::checkpoint(match value {
            SlotValue::List(_) | SlotValue::Object(_) | SlotValue::Blob(_) => Root::Stored,
            SlotValue::Symbol(symbol) => Root::Symbol(
                plan.source_metadata()
                    .and_then(|metadata| metadata.symbol(*symbol))
                    .is_some(),
            ),
            SlotValue::Null | SlotValue::Bool(_) | SlotValue::I64(_) | SlotValue::F64(_) => {
                Root::Scalar
            }
            _ => Root::Unknown,
        })
    })
}
