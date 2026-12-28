use super::order::{self, Row, Seen, Step};
use super::{EventSeq, JournalEvent, RunId, RuntimeError, RuntimeResult, WorkflowDigest, identity};

pub(super) struct AdmissionPrefix<'a> {
    pub(super) workflow_digest: WorkflowDigest,
    pub(super) admission: &'a JournalEvent,
    pub(super) trailing: &'a [JournalEvent],
    pub(super) seen: Seen,
}

pub(super) fn parse(run: RunId, events: &[JournalEvent]) -> RuntimeResult<AdmissionPrefix<'_>> {
    let (accepted, rest) = events.split_first().ok_or(RuntimeError::RunNotFound)?;
    let (admission, trailing) = rest.split_first().ok_or(RuntimeError::RunNotFound)?;
    let after_accepted = read_row(order::start(), run, accepted)?;
    let seen = read_row(after_accepted, run, admission)?;
    let JournalEvent::RunAccepted { workflow, .. } = accepted else {
        return Err(invalid_prefix());
    };
    Ok(AdmissionPrefix {
        workflow_digest: *workflow,
        admission,
        trailing,
        seen,
    })
}

/// Reads the next row of the prefix, or says why the run is not pristine.
pub(super) fn read_row(seen: Seen, run: RunId, event: &JournalEvent) -> RuntimeResult<Seen> {
    let (row, event_run, seq) = row(event);
    match order::read(seen, row, event_run == run, seq.get()) {
        Step::Goes(after) => Ok(after),
        Step::NotPristine => Err(invalid_prefix()),
        Step::Mismatch => Err(identity::mismatch()),
        Step::Overflow => Err(vb_storage::JournalError::SequenceOverflow.into()),
    }
}

fn row(event: &JournalEvent) -> (Row, RunId, EventSeq) {
    let row = match event {
        JournalEvent::RunAccepted { .. } => Row::Accepted,
        JournalEvent::RunAdmission { .. } => Row::Admitted { budgeted: false },
        JournalEvent::RunAdmissionBudget { .. } => Row::Admitted { budgeted: true },
        JournalEvent::CompatibilityDecisionEvent { .. } => Row::Compatibility,
        JournalEvent::TenantAdmissionEvent { .. } => Row::Tenant,
        JournalEvent::RunBudgetOriginEvent { .. } => Row::Origin,
        _ => Row::Other,
    };
    (row, event.run_id(), event.seq())
}

fn invalid_prefix() -> RuntimeError {
    RuntimeError::UnsupportedOperation {
        operation: "owned_activation_requires_pristine_prefix",
    }
}
