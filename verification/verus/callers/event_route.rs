const CALLS: [&str; 3] = ["event_route::legacy_route", "event_route::route", "event_route::affects_state"];
#[path = "crates/vb_storage/src/events/wire_category.rs"]
mod wire_category {
pub(super) fn journal_record_category(kind: RecordKind) -> Option<JournalRecordCategory> {
    crate::event_route::route(
        kind == RecordKind::RunContinuation,
        is_run_record(kind),
        is_step_record(kind),
        is_action_record(kind),
        is_wait_or_ask_record(kind),
        is_policy_record(kind),
        is_compat_record(kind),
    )
}
}
#[path = "crates/vb_storage/src/events/wire_legacy_current.rs"]
mod wire_legacy_current {
impl LegacyJournalEvent {
    fn category(&self) -> LegacyEventCategory {
        crate::event_route::legacy_route(
            self.is_run_event(),
            self.is_step_event(),
            self.is_action_event(),
        )
    }
}
}
#[path = "crates/vb_storage/src/journal/incident/mod.rs"]
mod incident {
#[inline]
fn is_lifecycle_affecting(event: &JournalEvent) -> bool {
    crate::event_route::affects_state(
        matches!(
            event,
            JournalEvent::PolicyDecisionEvent { .. }
                | JournalEvent::GateDecisionEvent { .. }
                | JournalEvent::GateOpenedEvent { .. }
                | JournalEvent::GateOpenedBoundEvent { .. }
                | JournalEvent::GateDecisionBoundEvent { .. }
                | JournalEvent::CompatibilityDecisionEvent { .. }
        ),
        matches!(event, JournalEvent::SuspensionDeadlineEvent { .. }),
        matches!(event, JournalEvent::TenantAdmissionEvent { .. }),
        matches!(event, JournalEvent::RunContinuation { .. }),
    )
}
}
