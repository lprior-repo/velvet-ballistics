const CALLS: [&str; 1] = ["window::moment"];

#[path = "crates/vb_runtime/src/manual_gate/bound_open.rs"]
mod bound_open {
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

}
