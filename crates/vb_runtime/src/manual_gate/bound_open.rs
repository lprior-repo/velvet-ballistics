use super::errors::GateError;
use super::window::{Moment, moment};
use vb_core::manual_gate::{
    ApproverId, BoundGateOutcomeRecord, BoundManualGate, GateOutcome, ManualGate,
};

pub(crate) fn check_bound_open(
    gate: &BoundManualGate,
    opened_at_ms: u64,
    requester: &ApproverId,
) -> Result<(), GateError> {
    if !gate.is_structurally_valid() {
        return Err(GateError::InvalidGate);
    }
    if !requester.is_valid() {
        return Err(GateError::InvalidRequester);
    }
    gate_deadline(&gate.gate, opened_at_ms)?;
    Ok(())
}

pub(crate) fn decision_matches_opening(
    record: &BoundGateOutcomeRecord,
    requester: &ApproverId,
    opened_at_ms: u64,
    opening_seq: u64,
) -> bool {
    super::gate_replay::opening(
        record.record.requester == *requester,
        record.record.opened_at_ms == opened_at_ms,
        record.opening_seq.get() == opening_seq,
    )
}

pub(crate) fn gate_deadline(gate: &ManualGate, opened_at_ms: u64) -> Result<u64, GateError> {
    gate.deadline_ms(opened_at_ms)
        .ok_or(GateError::DeadlineOverflow)
}

pub(crate) fn check_decision_window(
    gate: &ManualGate,
    opened_at_ms: u64,
    decided_at_ms: u64,
) -> Result<(), GateError> {
    match moment(opened_at_ms, gate.timeout_ms, decided_at_ms) {
        Moment::InTime => Ok(()),
        Moment::NoDeadline => Err(GateError::DeadlineOverflow),
        Moment::BeforeOpen => Err(GateError::DecisionBeforeOpen {
            opened_at_ms,
            decided_at_ms,
        }),
        Moment::Late(deadline_ms) => Err(GateError::DecisionAfterTimeout {
            deadline_ms,
            decided_at_ms,
        }),
    }
}

pub(crate) fn check_live_processing_window(
    gate: &ManualGate,
    opened_at_ms: u64,
    processed_at_ms: u64,
) -> Result<(), GateError> {
    match moment(opened_at_ms, gate.timeout_ms, processed_at_ms) {
        Moment::InTime | Moment::BeforeOpen => Ok(()),
        Moment::NoDeadline => Err(GateError::DeadlineOverflow),
        Moment::Late(deadline_ms) => Err(GateError::DecisionAfterTimeout {
            deadline_ms,
            decided_at_ms: processed_at_ms,
        }),
    }
}

pub(crate) fn check_escalation_window(
    gate: &ManualGate,
    opened_at_ms: u64,
    now_ms: u64,
) -> Result<(), GateError> {
    match moment(opened_at_ms, gate.timeout_ms, now_ms) {
        Moment::Late(_) => Ok(()),
        Moment::NoDeadline => Err(GateError::DeadlineOverflow),
        Moment::InTime | Moment::BeforeOpen => Err(GateError::NotTimedOut),
    }
}

pub(crate) fn check_recorded_window(
    gate: &ManualGate,
    opened_at_ms: u64,
    outcome: GateOutcome,
    decided_at_ms: u64,
) -> Result<(), GateError> {
    match outcome {
        GateOutcome::Escalated => check_escalation_window(gate, opened_at_ms, decided_at_ms),
        GateOutcome::Approved
        | GateOutcome::BreakGlassApproved
        | GateOutcome::Denied
        | GateOutcome::Delegated
        | GateOutcome::MoreEvidenceRequested => {
            check_decision_window(gate, opened_at_ms, decided_at_ms)
        }
    }
}

/// Recovery refuses an approving record that the requester made on their own gate.
pub(crate) fn check_recorded_separation(
    gate: &ManualGate,
    requester: &ApproverId,
    outcome: GateOutcome,
    approver: Option<&ApproverId>,
) -> Result<(), GateError> {
    let approving = matches!(
        outcome,
        GateOutcome::Approved | GateOutcome::BreakGlassApproved
    );
    if !super::gate_replay::separated(
        approving,
        gate.separation_applies(),
        approver == Some(requester),
    ) {
        return Err(GateError::ReplaySeparationViolation {
            gate: gate.id.get(),
        });
    }
    Ok(())
}

pub(crate) fn check_admitted_decision(
    record: &BoundGateOutcomeRecord,
    gate: &BoundManualGate,
    requester: &ApproverId,
    opened_at_ms: u64,
    opening_seq: u64,
) -> Result<(), GateError> {
    if !record.matches_bound_gate(gate)
        || !decision_matches_opening(record, requester, opened_at_ms, opening_seq)
    {
        return Err(GateError::ReplayBoundGateMismatch {
            gate: gate.gate.id.get(),
        });
    }
    check_recorded_window(
        &gate.gate,
        opened_at_ms,
        record.record.outcome,
        record.record.decided_at_ms,
    )
}
