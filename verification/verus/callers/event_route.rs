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
                | JournalEvent::RetryCheckpoint { .. }
        ),
        matches!(event, JournalEvent::SuspensionDeadlineEvent { .. }),
        matches!(event, JournalEvent::TenantAdmissionEvent { .. }),
        matches!(event, JournalEvent::RunContinuation { .. }),
    )
}
}
#[path = "crates/vb_runtime/src/journal/chunk_002c.rs"]
mod endpoint_storage_event {
impl StorageRuntimeJournal {
    fn storage_event(event: RuntimeJournalEvent, seq: EventSeq) -> RuntimeResult<JournalEvent> {
        let result = match storage_event_family(&event) {
            StorageEventFamily::Run => Self::run_storage_event(clone_for_dispatch(&event), seq),
            StorageEventFamily::Action => {
                Ok(Self::action_storage_event(clone_for_dispatch(&event), seq))
            }
            StorageEventFamily::Boundary => {
                Self::boundary_storage_event(clone_for_dispatch(&event), seq)
            }
        }?;
        result.ok_or_else(|| RuntimeError::UnsupportedRuntimeJournalEventMapping {
            event_kind: event.kind(),
        })
    }
}
}
#[path = "crates/vb_storage/src/events/wire_legacy_current.rs"]
mod endpoint_into_current_by_category {
fn into_current_by_category(event: LegacyJournalEvent) -> JournalEvent {
    match event.category() {
        LegacyEventCategory::Run => run::from_legacy(event),
        LegacyEventCategory::Step => step::from_legacy(event),
        LegacyEventCategory::Action => action::from_legacy(event),
        LegacyEventCategory::Wait => wait::from_legacy(event),
    }
}
}
