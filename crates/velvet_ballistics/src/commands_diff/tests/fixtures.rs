use vb_core::action::{ActionTicket, compute_action_idempotency_key};
use vb_storage::{EventSeq, JournalEvent};

use vb_core::{ActionId, CapabilitySet, RuntimePolicy, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::{RunId, manual_gate::*, policy::*};

use super::Check;
use vb_storage::{RunInputBinding, RunPolicyPin};
pub(super) fn continuation(
    run: RunId,
    seq: EventSeq,
    attempt: u16,
    byte: u8,
) -> Check<JournalEvent> {
    let mut bytes = vec![1, byte];
    let digest = blake3::derive_key("velvet-ballistics/run-continuation/v1", &bytes);
    bytes.extend_from_slice(&digest);
    let header = vb_storage::ContinuationCarrierHeader::new(
        run,
        seq,
        attempt,
        EventSeq::new(seq.get().saturating_sub(1)),
        digest,
    )?;
    let mut budget = vb_storage::ContinuationCarrierBudget::new(1_048_576, 67_108_864, 16_777_216)?;
    let record = vb_storage::encode_owned_continuation(header, &bytes, &mut budget)?;
    let key = vb_storage::keys::run_event_key(run, seq)?;
    let mut budget = vb_storage::ContinuationCarrierBudget::new(1_048_576, 67_108_864, 16_777_216)?;
    let event = vb_storage::decode_owned_continuation(&key, run, record.as_bytes(), &mut budget)?
        .into_event(&mut budget)?;
    check_condition!(matches!(event, JournalEvent::RunContinuation { .. }));
    Ok(event)
}

pub(super) fn gate_event(name: &str, run: RunId, seq: EventSeq) -> Check<JournalEvent> {
    let digest = |byte| GateDigest::from_bytes([byte; 32]);
    let requester = ApproverId::new("bob".into()).ok_or("requester")?;
    let gate = ManualGate {
        id: GateId::new(1),
        run,
        action: ActionId::new(1),
        risk: RiskClass::High,
        compensatable: false,
        required_role: ApproverRole::new("operator".into()).ok_or("role")?,
        separation_of_duties: SeparationOfDuties::DistinctFromRequester,
        evidence_bundle_digest: digest(1),
        prompt_digest: digest(2),
        timeout_ms: 1000,
        escalation_policy_digest: digest(3),
        break_glass_allowed: false,
        approval_reason_required: true,
    };
    let binding = GateBinding {
        artifact_digest: digest(4),
        policy_digest: digest(5),
        input_digest: digest(6),
        attempt: 1,
    };
    if name == "GateOpenedEvent" {
        return Ok(JournalEvent::GateOpenedEvent {
            run,
            seq,
            gate,
            requester,
            opened_at_ms: 100,
        });
    }
    if name == "GateOpenedBoundEvent" {
        return Ok(JournalEvent::GateOpenedBoundEvent {
            run,
            seq,
            gate: BoundManualGate { gate, binding },
            requester,
            opened_at_ms: 100,
        });
    }
    let record = GateOutcomeRecord {
        gate: gate.id,
        run,
        action: gate.action,
        decision: Some(GateDecision::Deny),
        outcome: GateOutcome::Denied,
        approver: Some(ApproverId::new("alice".into()).ok_or("approver")?),
        approver_role: Some(gate.required_role),
        requester,
        reason: Some("sensitive-operator-reason".into()),
        evidence_shown: true,
        evidence_bundle_digest: gate.evidence_bundle_digest,
        prompt_digest: gate.prompt_digest,
        escalation_policy_digest: gate.escalation_policy_digest,
        delegated_to: None,
        break_glass: false,
        break_glass_justification: None,
        opened_at_ms: 100,
        decided_at_ms: 200,
        receipt: None,
    };
    Ok(if name == "GateDecisionEvent" {
        JournalEvent::GateDecisionEvent {
            run,
            seq,
            record: Box::new(record),
        }
    } else {
        JournalEvent::GateDecisionBoundEvent {
            run,
            seq,
            record: Box::new(BoundGateOutcomeRecord {
                record,
                binding,
                opening_seq: OpeningSeq::new(0),
                operator_trust: Some(OperatorTrust::LocalSocketClaim),
                bound_receipt: None,
            }),
        }
    })
}

fn budget() -> vb_core::AggregateResourceBudget {
    vb_core::AggregateResourceBudget {
        max_steps_executable: 1,
        max_action_tickets: 1,
        max_parallel_in_flight: 1,
        max_retries_per_action: 1,
        max_gather_pages: 1,
        max_gather_items: 1,
        max_for_each_iterations: 1,
        max_together_branches: 1,
        max_repeat_attempts: 1,
        max_run_time_seconds: 1,
        max_result_bytes: 1,
        max_total_slots_written: 1,
        max_timer_entries: 1,
        max_trace_events: 1,
        max_queue_depth: 1,
        max_journal_batch_bytes: 1,
        max_ipc_payload_bytes: 1,
        max_blob_bytes: 1,
        max_input_bytes: 1,
        max_step_budget_per_tick: 1,
        max_transitions_per_tick: 1,
        max_open_gates: 1,
        max_signal_subscriptions: 1,
        max_incident_emissions: 1,
        max_transitions: 1,
        max_journal_bytes_total: 1,
        max_value_store_entries: 1,
        max_cost_units: 1,
    }
}
pub(super) fn ticket(run: RunId) -> ActionTicket {
    let ticket_seq = SeqNo::new(1);
    ActionTicket {
        run,
        step: StepIdx::new(0),
        seq: ticket_seq,
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: compute_action_idempotency_key(run, 1, ticket_seq, ActionId::new(0)),
        capacity: 2,
        fencing_token: 0,
    }
}
pub(super) fn policy(ticket: ActionTicket) -> DecisionRecord {
    DecisionRecord {
        ticket,
        admission: PinnedAdmissionPolicy::Artifact(PolicyDigest::from_bytes([3; 32])),
        current_live: CurrentPolicyIdentity::Configured {
            digest: PolicyDigest::from_bytes([2; 32]),
        },
        input_digest: PolicyDigest::from_bytes([1; 32]),
        taint: vb_core::Taint::Clean,
        outcome: DecisionCode::Allowed,
        layer: PolicyLayer::Live,
        emergency_influence: InfluenceState::NotEvaluated,
        compat_influence: InfluenceState::NotEvaluated,
    }
}

pub(super) fn timer(
    ticket: ActionTicket,
    time: u64,
) -> Check<vb_storage::retry_timer::RetryTimerV1> {
    let checkpoint = vec![217, 183, 199, 151];
    Ok(vb_storage::retry_timer::RetryTimerV1 {
        version: 1,
        failed_ticket: ticket,
        next_attempt: 2,
        generation: 1,
        scheduled_unix_ms: time,
        deadline_unix_ms: time.checked_add(10).ok_or("retry deadline overflow")?,
        checkpoint_digest: *blake3::hash(&checkpoint).as_bytes(),
        checkpoint,
    })
}

pub(super) fn admission(run: RunId, seq: EventSeq) -> [JournalEvent; 3] {
    let artifact_digest = WorkflowDigest::from_bytes([1; 32]);
    let input_digest = RunInputBinding::LegacyUnbound;
    let policy_pin = RunPolicyPin::Unverified;
    let policy = RuntimePolicy::Strict;
    [
        JournalEvent::RunAccepted {
            run,
            seq,
            workflow: artifact_digest,
        },
        JournalEvent::RunAdmission {
            run,
            seq,
            artifact_digest,
            input_digest,
            policy_pin,
            granted_capabilities: CapabilitySet::empty(),
            policy,
        },
        JournalEvent::RunAdmissionBudget {
            run,
            seq,
            artifact_digest,
            input_digest,
            policy_pin,
            granted_capabilities: CapabilitySet::empty(),
            policy,
            budget: budget(),
        },
    ]
}

pub(super) fn actions(run: RunId, seq: EventSeq, ticket: ActionTicket) -> Check<Vec<JournalEvent>> {
    use JournalEvent::*;
    let step = StepIdx::ZERO;
    let action = ticket.action;
    let attempt = 1;
    let output = SlotIdx::new(1);
    let action_abi_digest = WorkflowDigest::from_bytes([1; 32]);
    let value = postcard::to_allocvec(&vb_core::SlotValue::I64(1))?;
    Ok(vec![
        ActionScheduled {
            run,
            seq,
            step,
            action,
            attempt,
        },
        ActionFailedEvent {
            run,
            seq,
            step,
            action,
            attempt,
        },
        ActionCompletedEvent {
            run,
            seq,
            step,
            action,
            attempt,
        },
        ActionScheduledTicket {
            run,
            seq,
            ticket,
            input: SlotIdx::ZERO,
            output,
            action_abi_digest,
        },
        ActionCompletedEnvelope {
            run,
            seq,
            ticket,
            output,
            outcome: vb_storage::DurableActionOutcome::Ready,
            encoded_len: u32::try_from(value.len())?,
            value_digest: *blake3::hash(&value).as_bytes(),
            value,
            taint: vb_core::Taint::Secret,
            action_abi_digest,
        },
        ActionAbandoned { run, seq, ticket },
    ])
}
