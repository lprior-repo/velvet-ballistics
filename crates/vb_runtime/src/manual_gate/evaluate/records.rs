use super::GateRecordContext;
use vb_core::manual_gate::{GateDecisionInput, GateOutcome, GateOutcomeRecord};

pub(super) fn decision_record(
    context: GateRecordContext<'_>,
    input: &GateDecisionInput,
) -> GateOutcomeRecord {
    let gate = context.gate;
    GateOutcomeRecord {
        gate: gate.id,
        run: gate.run,
        action: gate.action,
        decision: Some(input.decision),
        outcome: GateOutcome::from_decision(input.decision),
        approver: Some(input.approver.clone()),
        approver_role: Some(input.approver_role.clone()),
        requester: context.requester.clone(),
        reason: input.reason.clone(),
        evidence_shown: input.evidence_shown,
        evidence_bundle_digest: gate.evidence_bundle_digest,
        prompt_digest: gate.prompt_digest,
        escalation_policy_digest: gate.escalation_policy_digest,
        delegated_to: None,
        break_glass: false,
        break_glass_justification: None,
        opened_at_ms: context.opened_at_ms,
        decided_at_ms: context.decided_at_ms,
        receipt: None,
    }
}

pub(super) fn timeout_record(context: GateRecordContext<'_>) -> GateOutcomeRecord {
    let gate = context.gate;
    GateOutcomeRecord {
        gate: gate.id,
        run: gate.run,
        action: gate.action,
        decision: None,
        outcome: GateOutcome::Escalated,
        approver: None,
        approver_role: None,
        requester: context.requester.clone(),
        reason: None,
        evidence_shown: false,
        evidence_bundle_digest: gate.evidence_bundle_digest,
        prompt_digest: gate.prompt_digest,
        escalation_policy_digest: gate.escalation_policy_digest,
        delegated_to: None,
        break_glass: false,
        break_glass_justification: None,
        opened_at_ms: context.opened_at_ms,
        decided_at_ms: context.decided_at_ms,
        receipt: None,
    }
}
