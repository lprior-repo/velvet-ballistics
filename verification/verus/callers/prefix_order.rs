const CALLS: [&str; 3] = ["order::read", "order::start", "order::has_origin"];

#[path = "crates/vb_runtime/src/shard/lifecycle/owned_activation/prefix/events.rs"]
mod events {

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
}

#[path = "crates/vb_runtime/src/shard/lifecycle/owned_activation/prefix/trailing.rs"]
mod trailing {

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
}
