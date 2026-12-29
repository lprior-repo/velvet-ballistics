//! Deliberately vary one field at a time, even for coupled payload/digest fields:
//! the comparison must not silently lose either half of a damaged record.
use super::{Check, catalog, compute_diff, events_differ, fixtures};
use vb_core::manual_gate::{ApproverId, GateDigest, GateId, RiskClass};
use vb_core::policy::{DecisionCode, InfluenceState, PolicyDigest, PolicyLayer};
use vb_core::{
    ActionId, ConstValue, RunId, RuntimePolicy, SlotIdx, StepIdx, Taint, WorkflowDigest,
};
use vb_storage::{EventSeq, JournalEvent as E, RunInputBinding, RunPolicyPin};

fn changed(left: &E, right: &E, field: &str) -> Check {
    check_assert_ne!(left, right, "no fixture drift for {field}");
    for (a, b) in [(left, right), (right, left)] {
        check_condition!(events_differ(a, b), "ignored {field}");
        let report = compute_diff(std::slice::from_ref(a), std::slice::from_ref(b));
        check_condition!(
            report
                .diffs
                .iter()
                .any(|d| d["kind"] == "changed" && d["index"] == 0),
            "missing {field}"
        );
    }
    Ok(())
}

macro_rules! drift {
    ($rows:ident, $kind:ident, $($first:ident $(.$rest:ident)* = $value:expr),+ $(,)?) => {{
        let base = $rows.iter().find(|row| matches!(row,E::$kind {..})).ok_or(stringify!($kind))?;
        $(
            let mut other = base.clone();
            let E::$kind { $first: target, .. } = &mut other else {return Err("fixture changed kind".into())};
            (*target)$(.$rest)* = $value;
            changed(base,&other,stringify!($kind.$first$(.$rest)*))?;
        )+
    }};
}

#[test]
fn step_attempt_action_and_slot_drift() -> Check {
    let rows = catalog::rows(1, 1, 100)?;
    let step = StepIdx::new(17);
    let action = ActionId::new(7);
    drift!(rows, StepStarted, step = step, attempt = 2);
    drift!(rows, StepFailed, step = step, attempt = 2);
    drift!(rows, StepSucceeded, step = step, output = SlotIdx::new(3));
    drift!(rows, WaitScheduledEvent, step = step, attempt = 2);
    drift!(rows, WaitResolvedEvent, step = step, attempt = 2);
    drift!(rows, AskScheduledEvent, step = step, attempt = 2);
    drift!(rows, AskAnsweredEvent, step = step, attempt = 2);
    drift!(rows, AskTimedOutEvent, step = step, attempt = 2);
    drift!(rows, RetryScheduledEvent, step = step, attempt = 2);
    drift!(rows, SuspensionDeadlineEvent, step = step, attempt = 2);
    drift!(
        rows,
        ActionScheduled,
        step = step,
        action = action,
        attempt = 2
    );
    drift!(
        rows,
        ActionFailedEvent,
        step = step,
        action = action,
        attempt = 2
    );
    drift!(
        rows,
        ActionCompletedEvent,
        step = step,
        action = action,
        attempt = 2
    );
    drift!(
        rows,
        SlotWrittenEvent,
        slot = SlotIdx::new(2),
        attempt = 2,
        value = Some(vec![1]),
        extra = Some(vec![3])
    );
    Ok(())
}

#[test]
fn endings_answers_and_continuations() -> Check {
    let rows = catalog::rows(1, 1, 100)?;
    drift!(
        rows,
        RunCancelled,
        attempt = 2,
        reason = Some("operator".into())
    );
    drift!(rows, RunKilled, attempt = 2);
    drift!(rows, RunFinished, attempt = 2, result = SlotIdx::new(5));
    drift!(rows, RunFailedEvent, attempt = 2);
    drift!(
        rows,
        RunAnswered,
        slot_idx = SlotIdx::new(2),
        answer = ConstValue::I64(2)
    );
    let carrier =
        |attempt, byte| fixtures::continuation(RunId::new(1), EventSeq::new(1), attempt, byte);
    changed(&carrier(1, 1)?, &carrier(2, 1)?, "continuation attempt")?;
    changed(&carrier(1, 1)?, &carrier(1, 2)?, "continuation component")
}

#[test]
fn retry_and_ticket_identity() -> Check {
    let rows = catalog::rows(1, 1, 100)?;
    let digest = WorkflowDigest::from_bytes([7; 32]);
    drift!(
        rows,
        RetryCheckpoint,
        attempt = 2,
        step = StepIdx::new(4),
        payload_digest = [9; 32],
        payload = vec![2]
    );
    drift!(
        rows,
        RetryTimerScheduled,
        step = StepIdx::new(2),
        attempt = 2,
        timer.version = 2,
        timer.failed_ticket.action = ActionId::new(2),
        timer.next_attempt = 3,
        timer.generation = 2,
        timer.checkpoint_digest = [42; 32],
        timer.checkpoint = vec![3]
    );
    drift!(
        rows,
        ActionScheduledTicket,
        ticket.attempt = 2,
        input = SlotIdx::new(5),
        output = SlotIdx::new(4),
        action_abi_digest = digest
    );
    // Ready is currently the only constructible DurableActionOutcome.
    drift!(
        rows,
        ActionCompletedEnvelope,
        ticket.attempt = 2,
        output = SlotIdx::new(2),
        value = vec![4],
        encoded_len = 300,
        taint = Taint::Clean,
        value_digest = [0; 32],
        action_abi_digest = digest
    );
    drift!(
        rows,
        ActionAbandoned,
        ticket.action = ActionId::new(2),
        ticket.step = StepIdx::new(3),
        ticket.run_attempt = 2,
        ticket.attempt = 2,
        ticket.idempotency_key = 17,
        ticket.capacity = 1,
        ticket.fencing_token = 9
    );
    Ok(())
}

#[test]
fn policy_admission_and_budget() -> Check {
    let rows = catalog::rows(1, 1, 100)?;
    let digest = WorkflowDigest::from_bytes([7; 32]);
    let grants =
        vb_core::CapabilitySet::from_grants(Box::new([vb_core::capability::Capability::new(
            "write".into(),
            ActionId::new(8),
        )]));
    drift!(rows, RunAccepted, workflow = digest);
    drift!(
        rows,
        RunAdmission,
        artifact_digest = digest,
        input_digest = RunInputBinding::Digest(digest),
        policy_pin = RunPolicyPin::Pinned(digest),
        granted_capabilities = grants.clone(),
        policy = RuntimePolicy::Journaled
    );
    drift!(
        rows,
        RunAdmissionBudget,
        artifact_digest = digest,
        input_digest = RunInputBinding::Digest(digest),
        policy_pin = RunPolicyPin::Pinned(digest),
        granted_capabilities = grants,
        policy = RuntimePolicy::Journaled,
        budget.max_run_time_seconds = 3,
        budget.max_cost_units = 2
    );
    drift!(
        rows,
        TenantAdmissionEvent,
        tenant = vb_core::TenantId::new(2),
        cost_units = 9
    );
    drift!(
        rows,
        PolicyDecisionEvent,
        decision.ticket.run_attempt = 2,
        decision.taint = Taint::Secret,
        decision.input_digest = PolicyDigest::from_bytes([7; 32]),
        decision.outcome = DecisionCode::Denied,
        decision.layer = PolicyLayer::Emergency,
        decision.compat_influence = InfluenceState::Active,
        decision.emergency_influence = InfluenceState::Inactive
    );
    drift!(
        rows,
        CompatibilityDecisionEvent,
        decision.rule_digest = [1; 32],
        decision.new_schema_digest = [2; 32],
        decision.old_schema_digest = [3; 32]
    );
    Ok(())
}

#[test]
fn gate_durations_bindings_and_authority() -> Check {
    let rows = catalog::rows(1, 1, 100)?;
    let requester = ApproverId::new("charlie".into()).ok_or("requester")?;
    let digest = GateDigest::from_bytes([42; 32]);
    drift!(
        rows,
        GateOpenedEvent,
        gate.id = GateId::new(2),
        gate.action = ActionId::new(8),
        gate.risk = RiskClass::Low,
        gate.timeout_ms = 999,
        gate.approval_reason_required = false,
        requester = requester.clone()
    );
    drift!(
        rows,
        GateOpenedBoundEvent,
        gate.gate.timeout_ms = 999,
        gate.binding.attempt = 2,
        gate.binding.artifact_digest = digest,
        requester = requester
    );
    drift!(
        rows,
        GateDecisionEvent,
        record.reason = None,
        record.approver = None,
        record.gate = GateId::new(2),
        record.prompt_digest = digest,
        record.evidence_shown = false
    );
    drift!(
        rows,
        GateDecisionBoundEvent,
        record.record.reason = None,
        record.binding.attempt = 2,
        record.binding.input_digest = digest,
        record.operator_trust = None
    );
    Ok(())
}
