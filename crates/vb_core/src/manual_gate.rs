#![forbid(unsafe_code)]

mod approver;
mod authorization;
mod binding;
mod bound;
mod decision;
mod gate;
mod gate_decision;
mod gate_identity;
mod identifiers;
mod kinds;
mod receipt;
mod receipt_shape;
mod record;
mod record_binding;

pub use approver::{ApproverId, ApproverRole, MAX_APPROVER_TEXT_LEN};
pub(crate) use authorization::separation_applies;
pub use authorization::{AuthorizationInput, AuthorizationKind, AuthorizationRefusal, authorize};
pub use binding::GateBinding;
pub use bound::{BoundApprovalReceipt, BoundGateOutcomeRecord, BoundManualGate, OpeningSeq};
pub use decision::GateDecisionInput;
pub use gate::ManualGate;
pub use gate_decision::GateDecision;
pub use identifiers::{GateDigest, GateId};
pub use kinds::{GateOutcome, OperatorTrust, RiskClass, SeparationOfDuties};
pub use receipt::ApprovalReceipt;
pub use record::GateOutcomeRecord;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{ActionId, RunId};

    fn digest(byte: u8) -> GateDigest {
        GateDigest::from_bytes([byte; 32])
    }

    fn role() -> Result<ApproverRole, String> {
        ApproverRole::new("deploy-approver".to_string())
            .ok_or_else(|| "invalid approver fixture".to_string())
    }

    fn person(value: &str) -> Result<ApproverId, String> {
        ApproverId::new(value.to_string()).ok_or_else(|| "invalid approver fixture".to_string())
    }

    fn gate() -> Result<ManualGate, String> {
        Ok(ManualGate {
            id: GateId::new(7),
            run: RunId::new(3),
            action: ActionId::new(9),
            risk: RiskClass::High,
            compensatable: false,
            required_role: role()?,
            separation_of_duties: SeparationOfDuties::DistinctFromRequester,
            evidence_bundle_digest: digest(1),
            prompt_digest: digest(2),
            timeout_ms: 1_000,
            escalation_policy_digest: digest(3),
            break_glass_allowed: true,
            approval_reason_required: true,
        })
    }

    #[test]
    fn digest_round_trips_bytes() {
        let bytes = [9_u8; 32];
        assert_eq!(GateDigest::from_bytes(bytes).as_bytes(), bytes);
    }

    #[test]
    fn gate_id_round_trips_value() {
        assert_eq!(GateId::new(42).get(), 42);
    }

    #[test]
    fn deadline_checked_addition_overflows_to_none() -> Result<(), String> {
        let gate = gate()?;
        check_assert_eq!(gate.deadline_ms(u64::MAX), None);
        check_assert_eq!(gate.deadline_ms(500), Some(1_500));
        Ok(())
    }

    #[test]
    fn separation_applies_always_for_high_risk() -> Result<(), String> {
        let mut gate = gate()?;
        gate.separation_of_duties = SeparationOfDuties::Disabled;
        check_condition!(gate.separation_applies());
        gate.risk = RiskClass::Low;
        check_condition!(!gate.separation_applies());
        gate.separation_of_duties = SeparationOfDuties::DistinctFromRequester;
        check_condition!(gate.separation_applies());
        Ok(())
    }

    #[test]
    fn evidence_display_required_only_for_high_non_compensatable() -> Result<(), String> {
        let mut gate = gate()?;
        check_condition!(gate.evidence_display_required());
        gate.compensatable = true;
        check_condition!(!gate.evidence_display_required());
        gate.compensatable = false;
        gate.risk = RiskClass::Medium;
        check_condition!(!gate.evidence_display_required());
        Ok(())
    }

    #[test]
    fn approver_text_validation_rejects_empty_and_overlong() -> Result<(), String> {
        check_condition!(ApproverRole::new(String::new()).is_none());
        check_condition!(ApproverId::new(String::new()).is_none());
        check_condition!(
            ApproverId::new(String::from("  alice  "))
                .map(|id| id.value().to_owned())
                .as_deref()
                == Some("alice")
        );
        check_condition!(
            ApproverRole::new(String::from("  operator  "))
                .map(|role| role.name().to_owned())
                .as_deref()
                == Some("operator")
        );
        let long = "x".repeat(MAX_APPROVER_TEXT_LEN + 1);
        check_condition!(ApproverRole::new(long.clone()).is_none());
        check_condition!(ApproverId::new(long).is_none());
        check_condition!(role()?.is_valid());
        check_condition!(person("alice")?.is_valid());
        Ok(())
    }

    #[test]
    fn receipt_bind_rejects_non_approval_decisions() -> Result<(), String> {
        for decision in [
            GateDecision::Deny,
            GateDecision::RequestMoreEvidence,
            GateDecision::Delegate,
        ] {
            check_condition!(
                ApprovalReceipt::bind(
                    GateId::new(7),
                    RunId::new(3),
                    decision,
                    person("alice")?,
                    digest(1),
                    digest(2),
                    100,
                    digest(4),
                )
                .is_none(),
                "decision {decision:?} must not produce a receipt"
            );
        }
        for decision in [GateDecision::Approve, GateDecision::BreakGlass] {
            check_condition!(
                ApprovalReceipt::bind(
                    GateId::new(7),
                    RunId::new(3),
                    decision,
                    person("alice")?,
                    digest(1),
                    digest(2),
                    100,
                    digest(4),
                )
                .is_some(),
                "decision {decision:?} must produce a receipt"
            );
        }
        Ok(())
    }

    #[test]
    fn outcome_from_decision_covers_all_five_decisions() {
        assert_eq!(
            GateOutcome::from_decision(GateDecision::Approve),
            GateOutcome::Approved
        );
        assert_eq!(
            GateOutcome::from_decision(GateDecision::Deny),
            GateOutcome::Denied
        );
        assert_eq!(
            GateOutcome::from_decision(GateDecision::RequestMoreEvidence),
            GateOutcome::MoreEvidenceRequested
        );
        assert_eq!(
            GateOutcome::from_decision(GateDecision::Delegate),
            GateOutcome::Delegated
        );
        assert_eq!(
            GateOutcome::from_decision(GateDecision::BreakGlass),
            GateOutcome::BreakGlassApproved
        );
    }

    #[test]
    fn record_structural_validation_accepts_approval_and_rejects_mismatch() -> Result<(), String> {
        let gate = gate()?;
        let receipt = ApprovalReceipt::bind(
            gate.id,
            gate.run,
            GateDecision::Approve,
            person("alice")?,
            gate.evidence_bundle_digest,
            gate.prompt_digest,
            100,
            digest(4),
        );
        let record = GateOutcomeRecord {
            gate: gate.id,
            run: gate.run,
            action: gate.action,
            decision: Some(GateDecision::Approve),
            outcome: GateOutcome::Approved,
            approver: Some(person("alice")?),
            approver_role: Some(role()?),
            requester: person("bob")?,
            reason: Some("checked".to_string()),
            evidence_shown: true,
            evidence_bundle_digest: gate.evidence_bundle_digest,
            prompt_digest: gate.prompt_digest,
            escalation_policy_digest: gate.escalation_policy_digest,
            delegated_to: None,
            break_glass: false,
            break_glass_justification: None,
            opened_at_ms: 0,
            decided_at_ms: 100,
            receipt,
        };
        check_condition!(record.is_structurally_valid());
        check_condition!(record.matches_gate(&gate));

        let mut denied_without_receipt = record.clone();
        denied_without_receipt.outcome = GateOutcome::Denied;
        denied_without_receipt.decision = Some(GateDecision::Deny);
        check_condition!(!denied_without_receipt.is_structurally_valid());

        let mut wrong_digest = record.clone();
        wrong_digest.evidence_bundle_digest = digest(99);
        check_condition!(!wrong_digest.matches_gate(&gate));
        Ok(())
    }

    mod extra;
}
