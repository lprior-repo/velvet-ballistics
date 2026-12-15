pub(super) fn pristine_tail(run: vb_core::RunId, events: &[vb_storage::JournalEvent]) -> bool {
    match events {
        [
            vb_storage::JournalEvent::CompatibilityDecisionEvent {
                run: owner,
                seq,
                decision,
            },
            vb_storage::JournalEvent::RunBudgetOriginEvent {
                run: origin_owner,
                seq: origin_seq,
                started_millis,
            },
        ] => {
            *owner == run
                && seq.get() == 2
                && *origin_owner == run
                && origin_seq.get() == 3
                && *started_millis > 0
                && decision.boundary == vb_storage::compat::CompatBoundary::IrVersion
                && decision.authorize_live_effect().is_ok()
        }
        _ => false,
    }
}
