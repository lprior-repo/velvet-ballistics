#![forbid(unsafe_code)]

use vb_core::ActionTicket;
use vb_core::manual_gate::{
    ApprovalReceipt, BoundApprovalReceipt, BoundGateOutcomeRecord, BoundManualGate,
    GateOutcomeRecord, ManualGate,
};
use vb_core::policy::DecisionRecord;
use vb_storage::OwnedContinuationCarrier;
use vb_storage::retry_timer::RetryTimerV1;

// Run-local coordinates are not semantic IDs. Keep keys, digests, attempts,
// fencing tokens and durations even when derived from a run.
pub(super) fn ticket(t: &ActionTicket) -> impl Eq + '_ {
    (
        t.step,
        t.action,
        t.run_attempt,
        t.attempt,
        t.idempotency_key,
        t.capacity,
        t.fencing_token,
    )
}

pub(super) fn timer(t: &RetryTimerV1) -> impl Eq + '_ {
    (
        t.version,
        ticket(&t.failed_ticket),
        t.next_attempt,
        t.generation,
        &t.checkpoint_digest,
        &t.checkpoint,
    )
}

pub(super) fn policy(d: &DecisionRecord) -> impl Eq + '_ {
    (
        ticket(&d.ticket),
        d.admission,
        d.current_live,
        d.input_digest,
        d.taint,
        d.outcome,
        d.layer,
        d.emergency_influence,
        d.compat_influence,
    )
}

pub(super) fn continuation(c: &OwnedContinuationCarrier) -> impl Eq + '_ {
    let header = c.header();
    (
        header.actual_attempt(),
        header.component_digest(),
        c.component(),
    )
}

pub(super) fn gate(g: &ManualGate) -> impl Eq + '_ {
    (
        g.id,
        g.action,
        g.risk,
        g.compensatable,
        &g.required_role,
        g.separation_of_duties,
        g.evidence_bundle_digest,
        g.prompt_digest,
        g.timeout_ms,
        g.escalation_policy_digest,
        g.break_glass_allowed,
        g.approval_reason_required,
    )
}

pub(super) fn bound_gate(g: &BoundManualGate) -> impl Eq + '_ {
    (gate(&g.gate), &g.binding)
}

fn receipt(r: &ApprovalReceipt) -> impl Eq + '_ {
    (
        r.gate,
        r.decision,
        &r.approver,
        r.evidence_bundle_digest,
        r.prompt_digest,
        r.digest,
    )
}

fn bound_receipt(r: &BoundApprovalReceipt) -> impl Eq + '_ {
    (
        receipt(&r.receipt),
        r.action,
        &r.requester,
        &r.approver_role,
        r.risk,
        r.separation,
        &r.binding,
        r.operator_trust,
        r.digest,
    )
}

pub(super) fn record(r: &GateOutcomeRecord) -> impl Eq + '_ {
    let actors = (&r.approver, &r.approver_role, &r.requester, &r.delegated_to);
    let evidence = (
        r.evidence_shown,
        r.evidence_bundle_digest,
        r.prompt_digest,
        r.escalation_policy_digest,
    );
    (
        r.gate,
        r.action,
        r.decision,
        r.outcome,
        actors,
        &r.reason,
        evidence,
        r.break_glass,
        &r.break_glass_justification,
        r.receipt.as_ref().map(receipt),
    )
}

pub(super) fn bound_record(r: &BoundGateOutcomeRecord) -> impl Eq + '_ {
    (
        record(&r.record),
        &r.binding,
        r.operator_trust,
        r.bound_receipt.as_ref().map(bound_receipt),
    )
}
