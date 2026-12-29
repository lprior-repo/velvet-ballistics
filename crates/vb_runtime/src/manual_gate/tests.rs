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

#[path = "tests_window_edges.rs"]
mod window_edges;

mod failed_run {
    use super::*;
    use vb_storage::{EventSeq, JournalEvent};

    fn history() -> Result<Vec<JournalEvent>, proptest::test_runner::TestCaseError> {
        let mut rows = Vec::new();
        for (id, run, seq) in [(7, 3, 1), (9, 4, 3), (11, 3, 5)] {
            let mut legacy = gate()?;
            legacy.id = GateId::new(id);
            legacy.run = RunId::new(run);
            let mut bound = bound_gate()?;
            bound.gate.id = GateId::new(id + 1);
            bound.gate.run = legacy.run;
            rows.push(gate_opened_event(
                legacy,
                0,
                person("bob")?,
                EventSeq::new(seq),
            ));
            rows.push(bound_gate_opened_event(
                bound,
                0,
                person("bob")?,
                EventSeq::new(seq + 1),
            ));
        }
        rows.push(JournalEvent::RunFailedEvent {
            run: RunId::new(3),
            seq: EventSeq::new(7),
            attempt: 1,
        });
        Ok(rows)
    }

    fn retry() -> JournalEvent {
        JournalEvent::RunRetried {
            run: RunId::new(3),
            seq: EventSeq::new(8),
            timestamp: vb_core::UtcTimestamp::UNIX_EPOCH,
        }
    }

    #[test]
    fn legacy_failure_clears_only_failed_run_before_retry() -> proptest::test_runner::TestCaseResult
    {
        let mut rows = history()?;
        let before = reconstruct_open_gates(&rows[..6])?;
        proptest::prop_assert_eq!(before.len(), 3);
        let survivor = vec![before[1].clone()];
        proptest::prop_assert_eq!(reconstruct_open_gates(&rows)?, survivor.clone());
        rows.push(retry());
        proptest::prop_assert_eq!(reconstruct_open_gates(&rows)?, survivor);
        rows.push(gate_opened_event(
            gate()?,
            100,
            person("bob")?,
            EventSeq::new(9),
        ));
        let after = reconstruct_open_gates(&rows)?;
        proptest::prop_assert_eq!(after.len(), 2);
        proptest::prop_assert_eq!(after[1].opened_at_ms, 100);
        Ok(())
    }

    #[test]
    fn bound_failure_clears_only_failed_run_before_retry() -> proptest::test_runner::TestCaseResult
    {
        let mut rows = history()?;
        let before = reconstruct_bound_open_gates(&rows[..6])?;
        proptest::prop_assert_eq!(before.len(), 3);
        let survivor = vec![before[1].clone()];
        proptest::prop_assert_eq!(reconstruct_bound_open_gates(&rows)?, survivor.clone());
        rows.push(retry());
        proptest::prop_assert_eq!(reconstruct_bound_open_gates(&rows)?, survivor);
        let mut next = bound_gate()?;
        next.gate.id = GateId::new(8);
        next.binding.attempt = 2;
        rows.push(bound_gate_opened_event(
            next,
            100,
            person("bob")?,
            EventSeq::new(9),
        ));
        let after = reconstruct_bound_open_gates(&rows)?;
        proptest::prop_assert_eq!(after.len(), 2);
        proptest::prop_assert_eq!(after[1].opening_seq, 9);
        Ok(())
    }
}
