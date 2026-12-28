use super::order::{self, Seen};
use super::{EventSeq, JournalEvent, RunId, RuntimeError, RuntimeResult, events::read_row};

pub(super) struct TrailingPrefix {
    pub(super) next_seq: EventSeq,
    pub(super) origin: Option<u64>,
    pub(super) tenant: Option<vb_core::ids::TenantId>,
}

/// Reads the rows after the admission. Each says once what the run starts with.
pub(super) fn parse(
    run: RunId,
    events: &[JournalEvent],
    mut seen: Seen,
) -> RuntimeResult<TrailingPrefix> {
    let mut origin = None;
    let mut tenant = None;
    for event in events {
        seen = read_row(seen, run, event)?;
        match event {
            JournalEvent::TenantAdmissionEvent { tenant: named, .. } => tenant = Some(*named),
            JournalEvent::RunBudgetOriginEvent { started_millis, .. } => {
                origin = Some(*started_millis);
            }
            _ => {}
        }
    }
    if !order::has_origin(seen) {
        return Err(RuntimeError::UnsupportedOperation {
            operation: "owned_activation_budget_origin_missing",
        });
    }
    Ok(TrailingPrefix {
        next_seq: EventSeq::new(seen.next),
        origin,
        tenant,
    })
}
