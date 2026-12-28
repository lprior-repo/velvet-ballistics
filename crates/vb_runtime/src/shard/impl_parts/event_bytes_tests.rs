use super::*;
use proptest::prelude::*;
use proptest::test_runner::TestCaseError;
use vb_core::manual_gate::{
    ApproverId, ApproverRole, BoundManualGate, GateBinding, GateDecision, GateDecisionInput,
    GateDigest, GateId, ManualGate, OperatorTrust, RiskClass, SeparationOfDuties,
};
use vb_storage::{EventSeq, JournalEvent};

fn person(name: &str) -> Result<ApproverId, TestCaseError> {
    ApproverId::new(name.to_owned()).ok_or_else(|| TestCaseError::fail("person"))
}

fn gate(id: u64, run: u64, action: u16, timeout_ms: u64) -> Result<BoundManualGate, TestCaseError> {
    let digest = |byte| GateDigest::from_bytes([byte; 32]);
    Ok(BoundManualGate {
        gate: ManualGate {
            id: GateId::new(id),
            run: RunId::new(run),
            action: vb_core::ActionId::new(action),
            risk: RiskClass::High,
            compensatable: false,
            required_role: ApproverRole::new("deploy".to_owned())
                .ok_or_else(|| TestCaseError::fail("role"))?,
            separation_of_duties: SeparationOfDuties::DistinctFromRequester,
            evidence_bundle_digest: digest(1),
            prompt_digest: digest(2),
            timeout_ms,
            escalation_policy_digest: digest(3),
            break_glass_allowed: true,
            approval_reason_required: true,
        },
        binding: GateBinding {
            artifact_digest: digest(4),
            policy_digest: digest(5),
            input_digest: digest(6),
            attempt: 1,
        },
    })
}

/// The length of the row that reaches the journal, counted without writing it.
fn length(event: &JournalEvent) -> Result<u64, TestCaseError> {
    let size = postcard::serialize_with_flavor(event, postcard::ser_flavors::Size::default())?;
    let (read, rest) = postcard::take_from_bytes::<JournalEvent>(&postcard::to_allocvec(event)?)
        .map(|(read, rest)| (read, rest.len()))?;
    prop_assert_eq!(&read, event);
    prop_assert_eq!(rest, 0);
    Ok(u64::try_from(size)?)
}

proptest! {
    /// A gate is charged for exactly the rows that it writes, so a run never
    /// goes over its journal budget by gates.
    #[test]
    fn a_gate_is_charged_for_its_own_rows(
        id in 1_u64.., run: u64, action: u16, seq in 1_u64.., opened in 1_u64..1_000_000,
        name in "[a-z]{1,40}", reason in "[a-z ]{1,80}[a-z]",
    ) {
        let gate = gate(id, run, action, 5_000)?;
        let requester = person("requester")?;
        let approver = person(&name)?;
        prop_assume!(approver != requester);
        let place = EventSeq::new(seq);
        let run = gate.gate.run;
        prop_assert_eq!(
            Shard::gate_opened_event_bytes(&gate.gate, opened, &requester, place)?,
            length(&JournalEvent::GateOpenedEvent {
                run, seq: place, gate: gate.gate.clone(), opened_at_ms: opened,
                requester: requester.clone(),
            })?
        );
        prop_assert_eq!(
            Shard::gate_opened_bound_event_bytes(&gate, opened, &requester, place)?,
            length(&JournalEvent::GateOpenedBoundEvent {
                run, seq: place, gate: gate.clone(), opened_at_ms: opened,
                requester: requester.clone(),
            })?
        );
        let input = GateDecisionInput {
            gate: gate.gate.id,
            decision: GateDecision::Approve,
            approver,
            approver_role: gate.gate.required_role.clone(),
            requester: requester.clone(),
            reason: Some(reason),
            evidence_shown: true,
            evidence_bundle_digest: gate.gate.evidence_bundle_digest,
            delegated_to: None,
            break_glass_justification: None,
            decided_at_ms: opened,
        };
        let record = crate::manual_gate::evaluate_bound_decision(
            &gate, opened, 1, &requester, OperatorTrust::InProcessCaller, &input,
        )?;
        prop_assert_eq!(
            Shard::gate_decision_bound_event_bytes(&record, place)?,
            length(&JournalEvent::GateDecisionBoundEvent {
                run, seq: place, record: Box::new(record.clone()),
            })?
        );
        prop_assert_eq!(
            Shard::gate_decision_event_bytes(&record.record, place)?,
            length(&JournalEvent::GateDecisionEvent {
                run, seq: place, record: Box::new(record.record.clone()),
            })?
        );
    }

    /// The value and the page of a slot row come back as they were written.
    #[test]
    fn a_slot_row_is_read_back(number: i64, slot: u16, run: u64, with_page: bool) {
        use crate::primitives::collect::{CollectFrameExtra, encode_finalization_extra};
        let value = vb_core::value::SlotValue::I64(number);
        let collector_slot = vb_core::SlotIdx::new(slot);
        let extra = with_page.then_some(CollectFrameExtra::Finalization {
            run_id: RunId::new(run),
            collector_slot,
        });
        let (bytes, page) = Shard::encode_slot_written_payload(value, extra)?;
        prop_assert_eq!(postcard::from_bytes::<vb_core::value::SlotValue>(&bytes)?, value);
        let expected = with_page.then(|| encode_finalization_extra(collector_slot)).transpose()?;
        prop_assert_eq!(page, expected);
    }
}
