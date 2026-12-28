const CALLS: [&str; 4] = ["grant_route::check_for", "grant_route::is_only", "grant_route::waits_after", "gate_authority::only"];

#[path = "crates/vb_runtime/src/runtime/registered_executor/gate_approval.rs"]
mod gate_approval {

pub(super) fn verify_live_dispatch(
    runtime: &Runtime,
    presented: ScopedDispatch<'_>,
    context: &RegisteredActionContext,
    ticket: ActionTicket,
) -> Result<(), RegisteredExecutionError> {
    let events = run_events(runtime, ticket.run)?;
    let authority = presented.scoped.authority();
    let shown = presented.gate_approval;
    match (
        check_for(route_authority(authority), shown.is_some()),
        authority,
        shown,
    ) {
        (Check::NoGate, _, _) => reject_gated_action(&events, ticket),
        (Check::Approval, ScopedGrantAuthority::BoundGate { receipt_digest }, Some(approval)) => {
            verify_bound_dispatch(
                &events,
                approval,
                receipt_digest,
                presented.scoped,
                context,
                ticket,
            )
        }
        _ => Err(ExecutorError::Unauthorized.into()),
    }
}

fn route_authority(authority: ScopedGrantAuthority) -> Authority {
    match authority {
        ScopedGrantAuthority::TrustedNonGate => Authority::Plain,
        ScopedGrantAuthority::BoundGate { .. } => Authority::Gate,
        ScopedGrantAuthority::Untrusted => Authority::Untrusted,
    }
}

pub(super) fn verify_reconcile(
    runtime: &Runtime,
    scoped: &ScopedGrant,
    context: &RegisteredActionContext,
    ticket: ActionTicket,
) -> Result<(), RegisteredExecutionError> {
    let events = run_events(runtime, ticket.run)?;
    let authority = scoped.authority();
    // A repeat finds the approval of a gate in the journal, so none is shown.
    let from_gate = matches!(authority, ScopedGrantAuthority::BoundGate { .. });
    match (check_for(route_authority(authority), from_gate), authority) {
        (Check::NoGate, _) => reject_gated_action(&events, ticket),
        (Check::Approval, ScopedGrantAuthority::BoundGate { receipt_digest }) => {
            let approval = super::gate_authority::unique_durable_approval(&events, receipt_digest)?;
            verify_bound_dispatch(&events, approval, receipt_digest, scoped, context, ticket)
        }
        _ => Err(ExecutorError::Unauthorized.into()),
    }
}

fn reject_gated_action(
    events: &[JournalEvent],
    ticket: ActionTicket,
) -> Result<(), RegisteredExecutionError> {
    if events
        .iter()
        .any(|event| gate_targets_action(event, ticket))
    {
        return Err(ExecutorError::Unauthorized.into());
    }
    Ok(())
}

fn gate_targets_action(event: &JournalEvent, ticket: ActionTicket) -> bool {
    match event {
        JournalEvent::GateOpenedEvent { gate, .. } => {
            gate.run == ticket.run && gate.action == ticket.action
        }
        JournalEvent::GateDecisionEvent { record, .. } => {
            record.run == ticket.run && record.action == ticket.action
        }
        JournalEvent::GateOpenedBoundEvent { gate, .. } => {
            gate.gate.run == ticket.run && gate.gate.action == ticket.action
        }
        JournalEvent::GateDecisionBoundEvent { record, .. } => {
            record.record.run == ticket.run && record.record.action == ticket.action
        }
        _ => false,
    }
}

fn unique_admission_binding(
    events: &[JournalEvent],
    run: vb_core::RunId,
) -> Result<(RunInputBinding, RunPolicyPin), RegisteredExecutionError> {
    only(events.iter().filter_map(|event| match event {
        JournalEvent::RunAdmission {
            run: event_run,
            input_digest,
            policy_pin,
            ..
        }
        | JournalEvent::RunAdmissionBudget {
            run: event_run,
            input_digest,
            policy_pin,
            ..
        } if *event_run == run => Some((*input_digest, *policy_pin)),
        _ => None,
    }))
}
}

#[path = "crates/vb_runtime/src/runtime/registered_executor/gate_authority.rs"]
mod gate_authority {

pub(super) fn only<T>(mut rows: impl Iterator<Item = T>) -> Result<T, RegisteredExecutionError> {
    let first = rows.next();
    let is_only = grant_route::is_only(first.is_some(), rows.next().is_some());
    first
        .filter(|_| is_only)
        .ok_or_else(|| ExecutorError::Unauthorized.into())
}

pub(super) fn verify_durable_pair(
    events: &[JournalEvent],
    approval: &BoundApprovalReceipt,
    ticket: ActionTicket,
) -> Result<(), RegisteredExecutionError> {
    if unique_durable_approval(events, approval.digest)? != approval {
        return Err(ExecutorError::Unauthorized.into());
    }
    let (gate, requester, opened_at_ms) = unique_opening(events, approval)?;
    verify_opening_matches(gate, approval)?;
    let mut pending: Option<PendingTicket> = None;
    for event in events {
        advance_pending_ticket(
            &mut pending,
            event,
            approval.opening_seq.get(),
            gate.gate.action,
        )?;
    }
    if pending.is_none_or(|(pending, _)| pending != ticket) {
        return Err(ExecutorError::Unauthorized.into());
    }
    verify_unique_decision(events, approval, (gate, requester, opened_at_ms))
}

fn unique_opening<'a>(
    events: &'a [JournalEvent],
    approval: &BoundApprovalReceipt,
) -> Result<GateOpening<'a>, RegisteredExecutionError> {
    only(events.iter().filter_map(|event| match event {
        JournalEvent::GateOpenedBoundEvent {
            run,
            seq,
            gate,
            opened_at_ms,
            requester,
        } if *run == approval.receipt.run && seq.get() == approval.opening_seq.get() => {
            Some((gate, requester, *opened_at_ms))
        }
        _ => None,
    }))
}

fn unique_decision<'a>(
    events: &'a [JournalEvent],
    approval: &BoundApprovalReceipt,
) -> Result<&'a BoundGateOutcomeRecord, RegisteredExecutionError> {
    only(events.iter().filter_map(|event| match event {
        JournalEvent::GateDecisionBoundEvent { run, seq, record }
            if *run == approval.receipt.run
                && record.opening_seq == approval.opening_seq
                && seq.get() > approval.opening_seq.get() =>
        {
            Some(record.as_ref())
        }
        _ => None,
    }))
}

pub(super) fn unique_durable_approval(
    events: &[JournalEvent],
    digest: GateDigest,
) -> Result<&BoundApprovalReceipt, RegisteredExecutionError> {
    only(
        events
            .iter()
            .filter_map(|event| match event {
                JournalEvent::GateDecisionBoundEvent { record, .. } => {
                    record.bound_receipt.as_ref()
                }
                _ => None,
            })
            .filter(|approval| approval.digest == digest),
    )
}
}

#[path = "crates/vb_runtime/src/runtime/registered_executor/gate_authority/pending_ticket.rs"]
mod pending_ticket {

pub(super) fn advance_pending_ticket(
    pending: &mut Option<PendingTicket>,
    event: &JournalEvent,
    opening_seq: u64,
    action: vb_core::ActionId,
) -> Result<(), RegisteredExecutionError> {
    let (effect, scheduled) = effect_of(*pending, event, opening_seq, action);
    match waits_after(pending.is_some(), effect) {
        None => return Err(ExecutorError::Unauthorized.into()),
        Some(false) => *pending = None,
        Some(true) => *pending = scheduled.or(*pending),
    }
    Ok(())
}

fn effect_of(
    pending: Option<PendingTicket>,
    event: &JournalEvent,
    opening_seq: u64,
    action: vb_core::ActionId,
) -> (Effect, Option<PendingTicket>) {
    if event.seq().get() >= opening_seq {
        return (Effect::Nothing, None);
    }
    let settles = match event {
        JournalEvent::ActionScheduledTicket {
            run, seq, ticket, ..
        } if ticket.action == action && *run == ticket.run => {
            return (Effect::Schedules, Some((*ticket, seq.get())));
        }
        JournalEvent::ActionCompletedEnvelope { ticket, .. }
        | JournalEvent::ActionAbandoned { ticket, .. } => completion_matches(pending, *ticket),
        JournalEvent::ActionFailedEvent { .. } => {
            pending.is_some_and(|entry| failure_matches_pending(entry, event))
        }
        _ => false,
    };
    let effect = if settles { Effect::Settles } else { Effect::Nothing };
    (effect, None)
}

fn completion_matches(pending: Option<PendingTicket>, ticket: ActionTicket) -> bool {
    pending.is_some_and(|(current, _)| current == ticket)
}

fn failure_matches_pending(pending: PendingTicket, event: &JournalEvent) -> bool {
    let (ticket, scheduled_seq) = pending;
    match event {
        JournalEvent::ActionFailedEvent {
            run,
            seq,
            step,
            action,
            attempt,
        } => {
            *run == ticket.run
                && seq.get() > scheduled_seq
                && *step == ticket.step
                && *action == ticket.action
                && *attempt == ticket.attempt
        }
        _ => false,
    }
}
}
