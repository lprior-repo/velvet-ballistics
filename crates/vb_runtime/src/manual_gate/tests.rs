use super::*;
use vb_core::ids::{ActionId, RunId};
use vb_core::manual_gate::{
    ApproverId, ApproverRole, BoundManualGate, GateBinding, GateDecision, GateDecisionInput,
    GateDigest, GateId, GateOutcome, ManualGate, OperatorTrust, RiskClass, SeparationOfDuties,
};

fn digest(byte: u8) -> GateDigest {
    GateDigest::from_bytes([byte; 32])
}

fn role() -> Result<ApproverRole, proptest::test_runner::TestCaseError> {
    ApproverRole::new("deploy-approver".to_string())
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))
}

fn person(value: &str) -> Result<ApproverId, proptest::test_runner::TestCaseError> {
    ApproverId::new(value.to_string())
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))
}

const OPENED_AT_MS: u64 = 0;
const OPENING_SEQ: u64 = 1;

fn opened_journal(
    gate: &BoundManualGate,
) -> Result<Vec<vb_storage::JournalEvent>, proptest::test_runner::TestCaseError> {
    Ok(vec![bound_gate_opened_event(
        gate.clone(),
        0,
        person("bob")?,
        vb_storage::EventSeq::new(1),
    )])
}

fn assert_opening_still_pending(
    journal: &[vb_storage::JournalEvent],
) -> proptest::test_runner::TestCaseResult {
    let open = reconstruct_bound_open_gates(journal)?;
    proptest::prop_assert_eq!(open.len(), 1, "opened gate must stay pending");
    let pending = open
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("pending gate missing"))?;
    proptest::prop_assert_eq!(pending.gate.gate.id.get(), 7);
    proptest::prop_assert_eq!(pending.opened_at_ms, 0);
    proptest::prop_assert_eq!(pending.opening_seq, 1);
    proptest::prop_assert_eq!(&pending.delegated_to, &None);
    Ok(())
}

fn gate() -> Result<ManualGate, proptest::test_runner::TestCaseError> {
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

fn bound_gate() -> Result<BoundManualGate, proptest::test_runner::TestCaseError> {
    Ok(BoundManualGate {
        gate: gate()?,
        binding: GateBinding {
            artifact_digest: digest(4),
            policy_digest: digest(5),
            input_digest: digest(6),
            attempt: 1,
        },
    })
}

fn input(
    decision: GateDecision,
) -> Result<GateDecisionInput, proptest::test_runner::TestCaseError> {
    Ok(GateDecisionInput {
        gate: GateId::new(7),
        decision,
        approver: person("alice")?,
        approver_role: role()?,
        requester: person("bob")?,
        reason: Some("checked the rollout plan".to_string()),
        evidence_shown: true,
        evidence_bundle_digest: digest(1),
        delegated_to: None,
        break_glass_justification: None,
        decided_at_ms: 500,
    })
}

mod legacy_decisions {
    use super::*;
    include!("tests_legacy_decisions.rs");
}

mod legacy_replay {
    use super::*;
    include!("tests_legacy_replay.rs");
}

mod legacy_recovery {
    use super::*;
    include!("tests_legacy_recovery.rs");
}

mod bound_receipts {
    use super::*;
    include!("tests_bound_receipts.rs");
}

mod bound_replay {
    use super::*;
    include!("tests_bound_replay.rs");
}

mod cold_recovery {
    use super::*;
    include!("bound_recovery_tests.rs");
}

mod negative_boundaries {
    use super::*;
    include!("tests_bound_boundaries.rs");
}

mod negative_limits {
    use super::*;
    include!("tests_bound_limits.rs");
}

mod negative_windows {
    use super::*;
    include!("tests_bound_windows.rs");
    include!("tests_bound_windows_replay.rs");
}

mod authorization_replay {
    use super::*;
    include!("tests_authorization_replay.rs");
}
