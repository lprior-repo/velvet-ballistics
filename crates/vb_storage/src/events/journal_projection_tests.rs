use crate::{EventSeq, JournalEvent, compat};
use vb_core::action::{ActionTicket, compute_action_idempotency_key};
use vb_core::workflow::LifecycleState;
use vb_core::{
    ActionId, CapabilitySet, ConstValue, RuntimePolicy, SeqNo, SlotIdx, StepIdx, WorkflowDigest,
};
use vb_core::{RunId, manual_gate::*, policy::*};

const ROWS: &str = include_str!("../../tests/fixtures/journal_projection.txt");

type Check<T> = Result<T, Box<dyn std::error::Error>>;

fn continuation(run: RunId, seq: EventSeq) -> Check<JournalEvent> {
    let mut bytes = vec![1];
    let digest = blake3::derive_key("velvet-ballistics/run-continuation/v1", &bytes);
    bytes.extend_from_slice(&digest);
    let header = crate::ContinuationCarrierHeader::new(run, seq, 1, EventSeq::ZERO, digest)?;
    let mut budget = crate::ContinuationCarrierBudget::new(1_048_576, 67_108_864, 16_777_216)?;
    let record = crate::encode_owned_continuation(header, &bytes, &mut budget)?;
    let key = crate::keys::run_event_key(run, seq)?;
    let mut budget = crate::ContinuationCarrierBudget::new(1_048_576, 67_108_864, 16_777_216)?;
    Ok(
        crate::decode_owned_continuation(&key, run, record.as_bytes(), &mut budget)?
            .into_event(&mut budget)?,
    )
}

fn gate_event(name: &str, run: RunId, seq: EventSeq) -> Check<JournalEvent> {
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
        reason: Some("denied".into()),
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

fn event(name: &str, run: RunId) -> Check<JournalEvent> {
    let seq = EventSeq::new(1);
    let ticket_seq = SeqNo::new(1);
    let ticket = ActionTicket {
        run,
        step: StepIdx::new(0),
        seq: ticket_seq,
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: compute_action_idempotency_key(run, 1, ticket_seq, ActionId::new(0)),
        capacity: 2,
        fencing_token: 0,
    };
    Ok(match name {
        "RetryTimerScheduled" => JournalEvent::RetryTimerScheduled {
            run,
            seq,
            step: StepIdx::new(0),
            attempt: 1,
            timer: crate::retry_timer::RetryTimerV1 {
                version: 1,
                failed_ticket: ticket,
                next_attempt: 2,
                generation: 1,
                scheduled_unix_ms: 1,
                deadline_unix_ms: 2,
                checkpoint_digest: *blake3::hash(&[1]).as_bytes(),
                checkpoint: vec![1],
            },
        },
        "RunAccepted" => JournalEvent::RunAccepted {
            run,
            seq,
            workflow: vb_core::WorkflowDigest::from_bytes([1; 32]),
        },
        "RunAdmission" => JournalEvent::RunAdmission {
            run,
            seq,
            artifact_digest: WorkflowDigest::from_bytes([1; 32]),
            input_digest: crate::RunInputBinding::LegacyUnbound,
            policy_pin: crate::RunPolicyPin::Unverified,
            granted_capabilities: CapabilitySet::empty(),
            policy: RuntimePolicy::Strict,
        },
        "RunAdmissionBudget" => JournalEvent::RunAdmissionBudget {
            run,
            seq,
            artifact_digest: WorkflowDigest::from_bytes([1; 32]),
            input_digest: crate::RunInputBinding::LegacyUnbound,
            policy_pin: crate::RunPolicyPin::Unverified,
            granted_capabilities: CapabilitySet::empty(),
            policy: RuntimePolicy::Strict,
            budget: vb_core::AggregateResourceBudget {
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
            },
        },
        "RetryCheckpoint" => JournalEvent::RetryCheckpoint {
            run,
            seq,
            attempt: 1,
            step: StepIdx::new(0),
            payload_digest: [0; 32],
            payload: vec![],
        },
        "StepStarted" => JournalEvent::StepStarted {
            run,
            seq,
            step: StepIdx::new(0),
            attempt: 1,
        },
        "StepSucceeded" => JournalEvent::StepSucceeded {
            run,
            seq,
            step: StepIdx::new(0),
            output: SlotIdx::new(0),
        },
        "StepFailed" => JournalEvent::StepFailed {
            run,
            seq,
            step: StepIdx::new(0),
            attempt: 1,
        },
        "ActionScheduled" => JournalEvent::ActionScheduled {
            run,
            seq,
            step: StepIdx::new(0),
            action: ActionId::new(0),
            attempt: 1,
        },
        "ActionCompletedEvent" => JournalEvent::ActionCompletedEvent {
            run,
            seq,
            step: StepIdx::new(0),
            action: ActionId::new(0),
            attempt: 1,
        },
        "ActionScheduledTicket" => JournalEvent::ActionScheduledTicket {
            run,
            seq,
            ticket,
            input: SlotIdx::new(0),
            output: SlotIdx::new(1),
            action_abi_digest: WorkflowDigest::from_bytes([1; 32]),
        },
        "ActionCompletedEnvelope" => {
            let value = postcard::to_allocvec(&vb_core::SlotValue::I64(1))?;
            let digest = *blake3::hash(&value).as_bytes();
            JournalEvent::ActionCompletedEnvelope {
                run,
                seq,
                ticket,
                output: SlotIdx::new(1),
                outcome: crate::DurableActionOutcome::Ready,
                encoded_len: u32::try_from(value.len())?,
                value,
                taint: vb_core::Taint::Clean,
                value_digest: digest,
                action_abi_digest: WorkflowDigest::from_bytes([1; 32]),
            }
        }
        "ActionAbandoned" => JournalEvent::ActionAbandoned { run, seq, ticket },
        "ActionFailedEvent" => JournalEvent::ActionFailedEvent {
            run,
            seq,
            step: StepIdx::new(0),
            action: ActionId::new(0),
            attempt: 1,
        },
        "SlotWrittenEvent" => JournalEvent::SlotWrittenEvent {
            run,
            seq,
            slot: SlotIdx::new(0),
            value: None,
            extra: None,
            attempt: 1,
        },
        "WaitScheduledEvent" => JournalEvent::WaitScheduledEvent {
            run,
            seq,
            step: StepIdx::new(0),
            attempt: 1,
        },
        "AskScheduledEvent" => JournalEvent::AskScheduledEvent {
            run,
            seq,
            step: StepIdx::new(0),
            attempt: 1,
        },
        "AskAnsweredEvent" => JournalEvent::AskAnsweredEvent {
            run,
            seq,
            step: StepIdx::new(0),
            attempt: 1,
        },
        "WaitResolvedEvent" => JournalEvent::WaitResolvedEvent {
            run,
            seq,
            step: StepIdx::new(0),
            attempt: 1,
        },
        "RetryScheduledEvent" => JournalEvent::RetryScheduledEvent {
            run,
            seq,
            step: StepIdx::new(0),
            attempt: 1,
        },
        "RunCancelled" => JournalEvent::RunCancelled {
            run,
            seq,
            attempt: 1,
            reason: None,
        },
        "RunKilled" => JournalEvent::RunKilled {
            run,
            seq,
            attempt: 1,
        },
        "RunFinished" => JournalEvent::RunFinished {
            run,
            seq,
            result: SlotIdx::new(0),
            attempt: 1,
        },
        "RunFailedEvent" => JournalEvent::RunFailedEvent {
            run,
            seq,
            attempt: 1,
        },
        "RunResumed" => JournalEvent::RunResumed {
            run,
            seq,
            timestamp: vb_core::UtcTimestamp::UNIX_EPOCH,
        },
        "RunRetried" => JournalEvent::RunRetried {
            run,
            seq,
            timestamp: vb_core::UtcTimestamp::UNIX_EPOCH,
        },
        "RunAnswered" => JournalEvent::RunAnswered {
            run,
            seq,
            slot_idx: SlotIdx::new(0),
            answer: ConstValue::I64(1),
            timestamp: vb_core::UtcTimestamp::UNIX_EPOCH,
        },
        "AskTimedOutEvent" => JournalEvent::AskTimedOutEvent {
            run,
            seq,
            step: StepIdx::new(0),
            attempt: 1,
        },
        "RunContinuation" => continuation(run, seq)?,
        "PolicyDecisionEvent" => JournalEvent::PolicyDecisionEvent {
            run,
            seq,
            decision: DecisionRecord {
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
            },
        },
        "GateDecisionEvent"
        | "GateOpenedEvent"
        | "GateOpenedBoundEvent"
        | "GateDecisionBoundEvent" => gate_event(name, run, seq)?,
        "CompatibilityDecisionEvent" => {
            let digest = compat::schema_version_digest(compat::CURRENT_IR_VERSION);
            JournalEvent::CompatibilityDecisionEvent {
                run,
                seq,
                decision: compat::decide_boundary(
                    compat::artifact_ir_version_inputs(compat::CURRENT_IR_VERSION),
                    digest,
                    digest,
                ),
            }
        }
        "TenantAdmissionEvent" => JournalEvent::TenantAdmissionEvent {
            run,
            seq,
            tenant: vb_core::TenantId::new(1),
            cost_units: 1,
        },
        "SuspensionDeadlineEvent" => JournalEvent::SuspensionDeadlineEvent {
            run,
            seq,
            step: StepIdx::new(0),
            attempt: 1,
            schedule_seq: EventSeq::new(2),
            deadline_unix_ms: 1,
        },
        "RunBudgetOriginEvent" => JournalEvent::RunBudgetOriginEvent {
            run,
            seq,
            started_millis: 0,
        },
        _ => return Err(format!("unmapped JournalEvent variant: {name}").into()),
    })
}

fn lifecycle_name(state: LifecycleState) -> Check<&'static str> {
    Ok(match state {
        LifecycleState::Pending => "Pending",
        LifecycleState::Active => "Active",
        LifecycleState::WaitingAnswer => "WaitingAnswer",
        LifecycleState::Cancelled => "Cancelled",
        LifecycleState::Completed => "Completed",
        LifecycleState::Failed => "Failed",
        _ => return Err(format!("unmapped lifecycle {state:?}").into()),
    })
}

fn probe_dispatch(history: &[JournalEvent], probe: &str, route: &str) -> Check<()> {
    use crate::recovery::{ActionReplayTracker, RecoveryError, replay_events};
    let mut tracker = ActionReplayTracker::new();
    let action = ActionId::new(0);
    tracker.mark_completed(action, StepIdx::ZERO);
    let abi = [(action, WorkflowDigest::from_bytes([1; 32]))];
    let observed = match replay_events(history, &mut tracker, &abi) {
        Ok(events) => {
            check_assert_eq!(events, history);
            ("Unchanged", "Ignore")
        }
        Err(RecoveryError::NonIdempotentActionBlocked { action: id, step })
            if id == action && step == StepIdx::ZERO =>
        {
            ("Resolved", "Action")
        }
        Err(RecoveryError::ReplayDivergence {
            step: StepIdx::ZERO,
            detail,
        }) if detail == "action completion envelope missing schedule ticket" => {
            ("MissingSchedule", "Envelope")
        }
        Err(RecoveryError::ReplayDivergence {
            step: StepIdx::ZERO,
            detail,
        }) if detail == "step 0 executed before previous step 1" => ("StepRegression", "Step"),
        Err(error) => return Err(error.into()),
    };
    check_assert_eq!(observed, (probe, route));
    check_condition!(tracker.has_completed(action, StepIdx::ZERO));
    check_condition!(!tracker.has_failed(action, StepIdx::ZERO));
    check_assert_eq!(tracker.scheduled_slots(action, StepIdx::ZERO), None);
    Ok(())
}

#[test]
fn journal_projection_replays_all_events() -> Check<()> {
    let mut variants = std::collections::HashSet::new();
    let dir = tempfile::tempdir()?;
    let journal = crate::FjallJournal::open(dir.path(), None)?;
    let mut cases = Vec::new();
    for (index, row) in ROWS.lines().enumerate() {
        let mut columns = row.split('|');
        let [
            Some(name),
            Some(lifecycle),
            Some(choice),
            Some(terminal),
            Some(attempt),
            Some(outcome),
            Some(probe),
            Some(route),
            None,
        ] = std::array::from_fn(|_| columns.next())
        else {
            return Err("invalid projection row".into());
        };
        let run = RunId::new(u64::try_from(index)?.checked_add(1).ok_or("run overflow")?);
        let current = event(name, run)?;
        check_condition!(
            variants.insert(std::mem::discriminant(&current)),
            "duplicate event {name}"
        );
        let history = [
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::ZERO,
                step: StepIdx::new(1),
                attempt: 1,
            },
            current,
        ];
        let result = match journal.append_strict_batch(&history) {
            Ok(()) => "Durable",
            Err(crate::JournalError::InvalidEvent) => "InvalidEvent",
            Err(error) => return Err(error.into()),
        };
        check_assert_eq!(result, outcome, "{name}");
        cases.push((
            history, name, lifecycle, choice, terminal, attempt, outcome, probe, route,
        ));
    }
    drop(journal);
    let reopened = crate::FjallJournal::open(dir.path(), None)?;
    for (expected, name, lifecycle, choice, terminal, attempt, outcome, probe, route) in cases {
        let persisted = reopened.events_for_run(expected[0].run_id())?;
        let history = if outcome == "Durable" {
            check_assert_eq!(persisted, expected, "{name}");
            persisted.as_slice()
        } else {
            check_condition!(persisted.is_empty(), "{name}");
            expected.as_slice()
        };
        probe_dispatch(history, probe, route)?;
        let [previous, current] = history else {
            return Err("expected two events".into());
        };
        check_assert_eq!(current.seq(), EventSeq::new(1), "{name}");
        check_assert_eq!(
            lifecycle_name(crate::event_to_lifecycle(current))?,
            lifecycle,
            "{name}"
        );
        check_assert_eq!(
            crate::recovery::is_terminal_event(current),
            terminal == "Yes",
            "{name}"
        );
        check_assert_eq!(
            current.attempt(),
            (attempt == "Some").then_some(1),
            "{name}"
        );
        let latest = crate::latest_lifecycle_event(history).ok_or("lost previous lifecycle")?;
        check_condition!(
            std::ptr::eq(
                latest,
                if choice == "Current" {
                    current
                } else {
                    previous
                }
            ),
            "{name}"
        );
        check_assert_eq!(
            crate::latest_lifecycle_event(std::slice::from_ref(current)),
            (choice == "Current").then_some(current),
            "{name}"
        );
    }
    check_assert_eq!(variants.len(), 38);
    Ok(())
}

// Numeric wire assignments are intentionally independent of RecordKind and its id table.
const STABLE_EVENTS: [(&str, u8); 37] = [
    ("RunAccepted", 10),
    ("StepStarted", 11),
    ("SlotWrittenEvent", 12),
    ("ActionScheduled", 13),
    ("ActionCompletedEvent", 14),
    ("ActionFailedEvent", 15),
    ("WaitScheduledEvent", 16),
    ("AskScheduledEvent", 17),
    ("AskAnsweredEvent", 18),
    ("RetryScheduledEvent", 19),
    ("StepFailed", 20),
    ("RunCancelled", 21),
    ("RunFinished", 22),
    ("RunFailedEvent", 23),
    ("RunAdmission", 24),
    ("RunResumed", 25),
    ("RunRetried", 26),
    ("RunAnswered", 27),
    ("RunKilled", 28),
    ("AskTimedOutEvent", 29),
    ("WaitResolvedEvent", 31),
    ("ActionAbandoned", 32),
    ("StepSucceeded", 33),
    ("ActionScheduledTicket", 34),
    ("ActionCompletedEnvelope", 35),
    ("RetryCheckpoint", 37),
    ("PolicyDecisionEvent", 38),
    ("GateDecisionEvent", 44),
    ("CompatibilityDecisionEvent", 45),
    ("RunAdmissionBudget", 47),
    ("GateOpenedEvent", 48),
    ("TenantAdmissionEvent", 49),
    ("RetryTimerScheduled", 51),
    ("GateOpenedBoundEvent", 54),
    ("GateDecisionBoundEvent", 55),
    ("RunBudgetOriginEvent", 56),
    ("SuspensionDeadlineEvent", 57),
];

fn check_stable_event(value: &JournalEvent, tag: u8, run: RunId) -> Check<()> {
    let mut bytes = postcard::to_allocvec(value)?;
    let mut prefix = vec![tag];
    let mut id = run.get();
    while id >= 128 {
        prefix.push(u8::try_from(id & 127)? | 128);
        id >>= 7;
    }
    prefix.extend([u8::try_from(id)?, 1]);
    if !bytes.starts_with(&prefix) || value.record_kind().id() != u16::from(tag) {
        return Err(format!("wrong tag or identity for {tag}").into());
    }
    for cut in 0..bytes.len() {
        let partial = bytes.get(..cut).ok_or("cut")?;
        if postcard::take_from_bytes::<JournalEvent>(partial).is_ok() {
            return Err(format!("tag {tag} accepted truncation at {cut}").into());
        }
    }
    bytes.extend([0xa5, 0x5a]);
    let (actual, tail) = postcard::take_from_bytes::<JournalEvent>(&bytes)?;
    if &actual != value || tail != [0xa5, 0x5a] {
        return Err(format!("tag {tag} lost fields or frame boundary").into());
    }
    Ok(())
}

#[test]
fn stable_wire_identity_and_frame_boundaries() -> Check<()> {
    for raw in [1, 127, 128, 16383, 16384, u64::MAX] {
        let run = RunId::new(raw);
        for (name, tag) in STABLE_EVENTS {
            check_stable_event(&event(name, run)?, tag, run)?;
        }
        let bound = crate::RunInputBinding::Digest(WorkflowDigest::from_bytes([2; 32]));
        let pinned = crate::RunPolicyPin::Pinned(WorkflowDigest::from_bytes([3; 32]));
        for (binding, pin, tag) in [
            (bound, crate::RunPolicyPin::Unverified, 36),
            (crate::RunInputBinding::LegacyUnbound, pinned, 39),
            (bound, pinned, 41),
        ] {
            let mut value = event("RunAdmission", run)?;
            let JournalEvent::RunAdmission {
                input_digest,
                policy_pin,
                ..
            } = &mut value
            else {
                return Err("expected admission".into());
            };
            *input_digest = binding;
            *policy_pin = pin;
            check_stable_event(&value, tag, run)?;
        }
    }
    Ok(())
}
