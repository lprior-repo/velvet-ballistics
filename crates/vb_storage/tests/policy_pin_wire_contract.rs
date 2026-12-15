#![forbid(unsafe_code)]

use vb_core::{RunId, WorkflowDigest};
use vb_storage::{
    RecordKind, RunPolicyPin,
    codec::{decode_journal_event, decode_record_header, encode_record},
    constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_BYTES},
    events::JournalEvent,
    inputs::RunInputBinding,
};

fn check_tag(payload: &[u8], expected_tag: u8) {
    assert_eq!(payload.first(), Some(&expected_tag));
}

fn check_roundtrip(event: &JournalEvent, decoded: &JournalEvent, envelope_kind: u16) {
    assert_eq!(envelope_kind, event.record_kind().id());
    assert_eq!(decoded, event);
    assert_eq!(decoded.run_id(), test_run());
    assert_eq!(decoded.seq(), vb_storage::EventSeq::new(1));
}

#[test]
fn admission_events_select_stable_tags() {
    let legacy = admission_event_unbound_unverified().record_kind();
    assert_eq!(legacy, RecordKind::RunAdmission);
    assert_eq!(legacy.id(), 24);
    let bound = admission_event_bound_unverified().record_kind();
    assert_eq!(bound, RecordKind::RunAdmissionBound);
    assert_eq!(bound.id(), 36);
    let pinned = admission_event_unbound_pinned().record_kind();
    assert_eq!(pinned, RecordKind::RunAdmissionPinned);
    assert_eq!(pinned.id(), 39);
    let bound_pinned = admission_event_bound_pinned().record_kind();
    assert_eq!(bound_pinned, RecordKind::RunAdmissionBoundPinned);
    assert_eq!(bound_pinned.id(), 41);
}

fn test_run() -> RunId {
    RunId::new(777_001)
}

fn test_policy_digest() -> WorkflowDigest {
    WorkflowDigest::from_bytes([0x53; 32])
}

fn test_input_digest() -> WorkflowDigest {
    WorkflowDigest::from_bytes([0x54; 32])
}

fn test_artifact_digest() -> WorkflowDigest {
    WorkflowDigest::from_bytes([0x55; 32])
}

fn test_granted_capabilities() -> vb_core::CapabilitySet {
    let cap = vb_core::Capability::new("network".into(), vb_core::ids::ActionId::new(42));
    vb_core::CapabilitySet::from_grants(Box::new([cap]))
}

fn admission_event_unbound_unverified() -> JournalEvent {
    JournalEvent::RunAdmission {
        run: test_run(),
        seq: vb_storage::EventSeq::new(1),
        artifact_digest: test_artifact_digest(),
        input_digest: RunInputBinding::LegacyUnbound,
        policy_pin: RunPolicyPin::Unverified,
        granted_capabilities: test_granted_capabilities(),
        policy: vb_core::RuntimePolicy::Relaxed,
    }
}

fn admission_event_bound_unverified() -> JournalEvent {
    JournalEvent::RunAdmission {
        run: test_run(),
        seq: vb_storage::EventSeq::new(1),
        artifact_digest: test_artifact_digest(),
        input_digest: RunInputBinding::Digest(test_input_digest()),
        policy_pin: RunPolicyPin::Unverified,
        granted_capabilities: test_granted_capabilities(),
        policy: vb_core::RuntimePolicy::Journaled,
    }
}

fn admission_event_unbound_pinned() -> JournalEvent {
    JournalEvent::RunAdmission {
        run: test_run(),
        seq: vb_storage::EventSeq::new(1),
        artifact_digest: test_artifact_digest(),
        input_digest: RunInputBinding::LegacyUnbound,
        policy_pin: RunPolicyPin::Pinned(test_policy_digest()),
        granted_capabilities: test_granted_capabilities(),
        policy: vb_core::RuntimePolicy::Strict,
    }
}

fn admission_event_bound_pinned() -> JournalEvent {
    JournalEvent::RunAdmission {
        run: test_run(),
        seq: vb_storage::EventSeq::new(1),
        artifact_digest: test_artifact_digest(),
        input_digest: RunInputBinding::Digest(test_input_digest()),
        policy_pin: RunPolicyPin::Pinned(test_policy_digest()),
        granted_capabilities: test_granted_capabilities(),
        policy: vb_core::RuntimePolicy::Strict,
    }
}

fn roundtrip_event(event: &JournalEvent) -> Result<JournalEvent, String> {
    let payload = postcard::to_allocvec(event).map_err(|e| format!("encode failed: {e}"))?;
    let expected_tag: u8 =
        u8::try_from(event.record_kind().id()).map_err(|_| "record kind id out of u8 range")?;
    check_tag(&payload, expected_tag);
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        event.record_kind(),
        1,
        event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )
    .map_err(|e| format!("record encode failed: {e}"))?;
    let (envelope, decoded) =
        decode_journal_event(&bytes, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES)
            .map_err(|e| format!("decode failed: {e}"))?;
    check_roundtrip(event, &decoded, envelope.record_kind);
    Ok(decoded)
}

#[test]
fn legacy_unbound_unverified_roundtrips_as_tag_24() -> Result<(), String> {
    let event = admission_event_unbound_unverified();
    roundtrip_event(&event)?;
    Ok(())
}

#[test]
fn digest_bound_unverified_roundtrips_as_tag_36() -> Result<(), String> {
    let event = admission_event_bound_unverified();
    roundtrip_event(&event)?;
    Ok(())
}

#[test]
fn unbound_pinned_roundtrips_as_tag_39() -> Result<(), String> {
    let event = admission_event_unbound_pinned();
    let decoded = roundtrip_event(&event)?;
    match &decoded {
        JournalEvent::RunAdmission {
            policy_pin: RunPolicyPin::Pinned(pin),
            ..
        } if *pin == test_policy_digest() => {}
        other => {
            return Err(format!("decoded event lost pinned policy: {:?}", other));
        }
    }
    Ok(())
}

#[test]
fn bound_pinned_roundtrips_as_tag_41() -> Result<(), String> {
    let event = admission_event_bound_pinned();
    let decoded = roundtrip_event(&event)?;
    match &decoded {
        JournalEvent::RunAdmission {
            input_digest: RunInputBinding::Digest(input),
            policy_pin: RunPolicyPin::Pinned(pin),
            ..
        } if *input == test_input_digest() && *pin == test_policy_digest() => {}
        other => {
            return Err(format!(
                "decoded event lost input or policy identity: {:?}",
                other
            ));
        }
    }
    Ok(())
}

#[test]
fn all_admission_record_kinds_have_stable_ids() {
    assert_eq!(RecordKind::RunAdmission.id(), 24);
    assert_eq!(RecordKind::RunAdmissionBound.id(), 36);
    assert_eq!(RecordKind::RunAdmissionPinned.id(), 39);
    assert_eq!(RecordKind::RunAdmissionBoundPinned.id(), 41);
}

fn check_wire_header(kind: u16, sequence: u64, event: &JournalEvent, bytes: &[u8], payload: &[u8]) {
    assert_eq!(kind, event.record_kind().id());
    assert_eq!(payload.first().copied().map(u16::from), Some(kind));
    assert_eq!(sequence, event.seq().get());
    assert_eq!(bytes.get(RECORD_HEADER_BYTES..), Some(payload));
}

#[test]
fn wire_envelope_kind_matches_event_record_kind() -> Result<(), String> {
    let event = admission_event_bound_pinned();
    let payload = postcard::to_allocvec(&event).map_err(|e| format!("encode failed: {e}"))?;
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        event.record_kind(),
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )
    .map_err(|e| format!("record encode failed: {e}"))?;
    let header = decode_record_header(&bytes, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES)
        .map_err(|e| format!("header decode failed: {e}"))?;
    check_wire_header(
        header.record_kind,
        header.sequence,
        &event,
        &bytes,
        &payload,
    );
    Ok(())
}
