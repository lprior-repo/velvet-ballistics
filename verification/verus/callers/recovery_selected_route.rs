const CALLS: [&str; 4] = [
    "selected_route::selected",
    "selected_route::retry",
    "selected_route::immediate",
    "selected_route::checkpoint",
];

#[path = "crates/vb_storage/src/recovery/replay/owned_for_each/supported_route.rs"]
mod supported_route {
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
}
