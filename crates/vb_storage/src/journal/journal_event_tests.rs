use crate::{
    RunInputBinding, RunPolicyPin,
    codec::encode_record,
    constants::{
        CRC_OFFSET, CURRENT_SCHEMA_VERSION, MAGIC_BLOB, MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_BYTES,
    },
    decode_record,
    error::JournalError,
    events::JournalEvent,
    journal::parse_event,
    types::EventSeq,
};
use vb_core::{
    ActionId, AggregateResourceBudget, CapabilitySet, RunId, RuntimePolicy, SlotIdx, StepIdx,
    WorkflowDigest,
};

#[test]
fn parse_event_accepts_valid_slot_written_event() -> crate::test_assertions::TestResult {
    let event = JournalEvent::SlotWrittenEvent {
        run: RunId::new(42),
        seq: EventSeq::new(5),
        slot: SlotIdx::new(3),
        value: None,
        extra: None,
        attempt: 2,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        event.record_kind(),
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;

    let result = parse_event(&bytes);

    let parsed = result?;
    match parsed {
        JournalEvent::SlotWrittenEvent {
            run,
            seq,
            slot,
            value,
            extra,
            attempt,
        } => {
            check_assert_eq!(run, RunId::new(42), "run_id must match");
            check_assert_eq!(seq, EventSeq::new(5), "seq must match");
            check_assert_eq!(slot, SlotIdx::new(3), "slot must match");
            check_condition!(value.is_none(), "value must be None");
            check_condition!(extra.is_none(), "extra must be None");
            check_assert_eq!(attempt, 2, "attempt must match");
        }
        other => return Err(format!("expected SlotWrittenEvent, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn parse_event_accepts_valid_run_accepted_event() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunAccepted {
        run: RunId::new(100),
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([0xAA; 32]),
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        event.record_kind(),
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;

    let result = parse_event(&bytes);

    let parsed = result?;
    check_assert_eq!(parsed.run_id(), RunId::new(100));
    check_assert_eq!(parsed.seq(), EventSeq::new(0));
    check_condition!(parsed.is_valid());
    Ok(())
}

#[test]
fn parse_event_rejects_header_payload_kind_mismatch_for_ask_timed_out() -> Result<(), JournalError>
{
    let event = JournalEvent::AskTimedOutEvent {
        run: RunId::new(101),
        seq: EventSeq::new(4),
        step: StepIdx::new(2),
        attempt: 1,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        crate::RecordKind::AskAnswered,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;

    match parse_event(&bytes) {
        Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind,
            payload_kind,
        }) if envelope_kind == crate::RecordKind::AskAnswered.id()
            && payload_kind == crate::RecordKind::AskTimedOut.id() =>
        {
            Ok(())
        }
        Ok(_) | Err(_) => Err(JournalError::InvalidEvent),
    }
}

#[test]
fn parse_event_rejects_ask_timed_out_envelope_with_ask_answered_payload() -> Result<(), JournalError>
{
    let event = JournalEvent::AskAnsweredEvent {
        run: RunId::new(102),
        seq: EventSeq::new(5),
        step: StepIdx::new(3),
        attempt: 1,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        crate::RecordKind::AskTimedOut,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;

    match parse_event(&bytes) {
        Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind,
            payload_kind,
        }) if envelope_kind == crate::RecordKind::AskTimedOut.id()
            && payload_kind == crate::RecordKind::AskAnswered.id() =>
        {
            Ok(())
        }
        other => {
            eprintln!(
                "parse_event must reject AskTimedOut(29) envelope carrying AskAnswered payload, got {other:?}"
            );
            Err(JournalError::InvalidEvent)
        }
    }
}

#[test]
fn parse_event_rejects_ask_answered_envelope_with_ask_timed_out_payload() -> Result<(), JournalError>
{
    let event = JournalEvent::AskTimedOutEvent {
        run: RunId::new(103),
        seq: EventSeq::new(6),
        step: StepIdx::new(4),
        attempt: 1,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        crate::RecordKind::AskAnswered,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;

    match parse_event(&bytes) {
        Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind,
            payload_kind,
        }) if envelope_kind == crate::RecordKind::AskAnswered.id()
            && payload_kind == crate::RecordKind::AskTimedOut.id() =>
        {
            Ok(())
        }
        other => {
            eprintln!(
                "parse_event must reject AskAnswered(18) envelope carrying AskTimedOut payload, got {other:?}"
            );
            Err(JournalError::InvalidEvent)
        }
    }
}

#[test]
fn parse_event_rejects_wrong_magic_magic_blob() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunAccepted {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([0; 32]),
    };
    let mut bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        event.record_kind(),
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    bytes
        .get_mut(0..4)
        .ok_or("bytes fixture index out of range")?
        .copy_from_slice(&MAGIC_BLOB.to_le_bytes());

    let result = parse_event(&bytes);

    match result {
        Err(JournalError::BadMagic { found }) => {
            check_assert_eq!(found, MAGIC_BLOB, "found magic must be MAGIC_BLOB");
        }
        other => return Err(format!("expected BadMagic error, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn parse_event_rejects_magic_all_zeros() -> crate::test_assertions::TestResult {
    let mut bytes = vec![0u8; RECORD_HEADER_BYTES];
    bytes
        .get_mut(0..4)
        .ok_or("bytes fixture index out of range")?
        .copy_from_slice(&0x0000_0000u32.to_le_bytes());
    bytes
        .get_mut(4..6)
        .ok_or("bytes fixture index out of range")?
        .copy_from_slice(&1u16.to_le_bytes());

    let result = parse_event(&bytes);

    match result {
        Err(JournalError::BadMagic { found }) => {
            check_assert_eq!(found, 0x0000_0000, "found magic must be zero");
        }
        other => return Err(format!("expected BadMagic, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn parse_event_rejects_magic_0xffff_ffff() -> crate::test_assertions::TestResult {
    let bytes = vec![0xFFu8; RECORD_HEADER_BYTES];
    let result = parse_event(&bytes);

    match result {
        Err(JournalError::BadMagic { found }) => {
            check_assert_eq!(found, 0xFFFF_FFFF, "found magic must be 0xFFFFFFFF");
        }
        other => return Err(format!("expected BadMagic, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn parse_event_rejects_empty_input() -> crate::test_assertions::TestResult {
    let data: &[u8] = &[];

    let result = parse_event(data);

    match result {
        Err(JournalError::UnexpectedEof) => {}
        other => return Err(format!("expected UnexpectedEof, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn parse_event_rejects_input_shorter_than_header() -> crate::test_assertions::TestResult {
    let data = vec![0u8; RECORD_HEADER_BYTES - 1];

    let result = parse_event(&data);

    match result {
        Err(JournalError::UnexpectedEof) => {}
        other => return Err(format!("expected UnexpectedEof, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn parse_event_rejects_truncated_payload() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunAccepted {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([0; 32]),
    };
    let full = encode_record(
        MAGIC_JOURNAL_EVENT,
        event.record_kind(),
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let truncated = full
        .get(..RECORD_HEADER_BYTES + 1)
        .ok_or("full fixture index out of range")?;

    let result = parse_event(truncated);

    match result {
        Err(JournalError::UnexpectedEof) => {}
        other => return Err(format!("expected UnexpectedEof, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn parse_event_rejects_corrupt_payload() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunAccepted {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([2; 32]),
    };
    let mut bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        event.record_kind(),
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    if let Some(byte) = bytes.get_mut(RECORD_HEADER_BYTES) {
        *byte = byte.wrapping_add(1);
    }

    let result = parse_event(&bytes);

    match result {
        Err(JournalError::PayloadDigestMismatch) => {}
        other => return Err(format!("expected PayloadDigestMismatch, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn parse_event_rejects_future_schema_version() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunAccepted {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([3; 32]),
    };
    let mut bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        event.record_kind(),
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let future_version: u16 = CURRENT_SCHEMA_VERSION + 1;
    bytes
        .get_mut(4..6)
        .ok_or("bytes fixture index out of range")?
        .copy_from_slice(&future_version.to_le_bytes());
    let checksum = crc32c::crc32c(
        bytes
            .get(..CRC_OFFSET)
            .ok_or("bytes fixture index out of range")?,
    );
    bytes
        .get_mut(CRC_OFFSET..CRC_OFFSET + 4)
        .ok_or("bytes fixture index out of range")?
        .copy_from_slice(&checksum.to_le_bytes());

    let result = parse_event(&bytes);

    match result {
        Err(JournalError::UnsupportedSchemaVersion { version }) => {
            check_assert_eq!(version, future_version, "version must be future schema");
        }
        other => return Err(format!("expected UnsupportedSchemaVersion, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn parse_event_rejects_unknown_record_kind() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunAccepted {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([4; 32]),
    };
    let mut bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        event.record_kind(),
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    bytes
        .get_mut(6..8)
        .ok_or("bytes fixture index out of range")?
        .copy_from_slice(&999u16.to_le_bytes());
    let checksum = crc32c::crc32c(
        bytes
            .get(..CRC_OFFSET)
            .ok_or("bytes fixture index out of range")?,
    );
    bytes
        .get_mut(CRC_OFFSET..CRC_OFFSET + 4)
        .ok_or("bytes fixture index out of range")?
        .copy_from_slice(&checksum.to_le_bytes());

    let result = parse_event(&bytes);

    match result {
        Err(JournalError::UnknownRecordKind { kind }) => {
            check_assert_eq!(kind, 999, "unknown kind must be 999");
        }
        other => return Err(format!("expected UnknownRecordKind, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn parse_event_rejects_retired_capability_grant_record() -> crate::test_assertions::TestResult {
    let mut payload_bytes = postcard::to_allocvec(&46u16)?;
    payload_bytes.extend_from_slice(&[0u8; 8]);
    let bytes = crate::codec::payload::encode_record_payload(
        MAGIC_JOURNAL_EVENT,
        crate::RecordKind::CapabilityGrant,
        0,
        &payload_bytes,
        u32::try_from(payload_bytes.len())?,
    )?;

    let result = parse_event(&bytes);

    match result {
        Err(JournalError::PostcardDecodeFailed(_)) => {}
        other => return Err(format!("expected PostcardDecodeFailed, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn parse_event_rejects_minimum_structural_record_with_zero_run() -> Result<(), JournalError> {
    let event = JournalEvent::RunAccepted {
        run: RunId::new(0),
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([0; 32]),
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        event.record_kind(),
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;

    let result = parse_event(&bytes);

    match result {
        Err(JournalError::InvalidEvent) => Ok(()),
        Ok(_) | Err(_) => Err(JournalError::InvalidEvent),
    }
}

#[test]
fn is_valid_returns_true_for_fully_valid_slot_written_event() {
    let event = JournalEvent::SlotWrittenEvent {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        slot: SlotIdx::new(0),
        value: None,
        extra: None,
        attempt: 1,
    };

    let valid = event.is_valid();

    assert!(valid, "fully valid event must return true");
}

#[test]
fn is_valid_returns_false_for_zero_run_id() {
    let event = JournalEvent::RunAccepted {
        run: RunId::ZERO,
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([0; 32]),
    };

    let valid = event.is_valid();

    assert!(!valid, "zero run_id must invalidate event");
}

#[test]
fn is_valid_returns_false_for_slot_written_with_max_seq() {
    let event = JournalEvent::SlotWrittenEvent {
        run: RunId::new(1),
        seq: EventSeq::MAX,
        slot: SlotIdx::new(0),
        value: None,
        extra: None,
        attempt: 1,
    };

    let valid = event.is_valid();

    assert!(
        !valid,
        "seq == EventSeq::MAX must invalidate SlotWrittenEvent"
    );
}

#[test]
fn is_valid_returns_false_for_attempt_zero() {
    let event = JournalEvent::StepStarted {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        step: StepIdx::new(0),
        attempt: 0,
    };

    let valid = event.is_valid();

    assert!(!valid, "attempt == 0 must invalidate event");
}

#[test]
fn is_valid_returns_true_for_run_accepted_event() {
    let event = JournalEvent::RunAccepted {
        run: RunId::new(42),
        seq: EventSeq::ZERO,
        workflow: WorkflowDigest::from_bytes([0xBB; 32]),
    };

    let valid = event.is_valid();

    assert!(valid, "valid RunAccepted must return true");
}

#[test]
fn is_valid_returns_false_for_run_finished_with_zero_attempt() {
    let event = JournalEvent::RunFinished {
        run: RunId::new(1),
        seq: EventSeq::new(5),
        result: SlotIdx::new(0),
        attempt: 0,
    };

    let valid = event.is_valid();

    assert!(!valid, "attempt == 0 must invalidate RunFinished");
}

#[test]
fn parse_event_result_is_valid_is_true_for_all_variants() -> crate::test_assertions::TestResult {
    let run = RunId::new(1);
    let digest = WorkflowDigest::from_bytes([0xCC; 32]);

    let variants: Vec<JournalEvent> = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::RunAdmission {
            input_digest: crate::RunInputBinding::LegacyUnbound,
            run,
            seq: EventSeq::new(1),
            artifact_digest: digest,
            granted_capabilities: CapabilitySet::empty(),
            policy: vb_core::RuntimePolicy::Relaxed,
            policy_pin: crate::RunPolicyPin::Unverified,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::new(0),
            output: SlotIdx::new(0),
        },
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::new(0),
            action: ActionId::new(1),
            attempt: 1,
        },
        JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(5),
            step: StepIdx::new(0),
            action: ActionId::new(1),
            attempt: 1,
        },
        JournalEvent::ActionFailedEvent {
            run,
            seq: EventSeq::new(6),
            step: StepIdx::new(0),
            action: ActionId::new(1),
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(7),
            slot: SlotIdx::new(0),
            value: None,
            extra: None,
            attempt: 1,
        },
        JournalEvent::WaitScheduledEvent {
            run,
            seq: EventSeq::new(8),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::AskScheduledEvent {
            run,
            seq: EventSeq::new(9),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::AskAnsweredEvent {
            run,
            seq: EventSeq::new(10),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::RetryScheduledEvent {
            run,
            seq: EventSeq::new(11),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::RunCancelled {
            run,
            seq: EventSeq::new(12),
            attempt: 1,
            reason: None,
        },
        JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(13),
            result: SlotIdx::new(0),
            attempt: 1,
        },
        JournalEvent::RunFailedEvent {
            run,
            seq: EventSeq::new(14),
            attempt: 1,
        },
    ];

    for event in variants {
        let bytes = encode_record(
            MAGIC_JOURNAL_EVENT,
            event.record_kind(),
            event.seq().get(),
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;

        let parsed = parse_event(&bytes)?;
        check_condition!(
            parsed.is_valid(),
            "parsed event {:?} should be valid",
            parsed
        );
    }
    Ok(())
}

#[test]
fn parse_event_rejects_payload_exceeding_max() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunAccepted {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([5; 32]),
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        event.record_kind(),
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;

    let result = decode_record::<JournalEvent>(&bytes, MAGIC_JOURNAL_EVENT, 1);

    match result {
        Err(JournalError::PayloadTooLarge { len, max }) => {
            check_condition!(len > 1, "len must exceed max");
            check_assert_eq!(max, 1, "max must be 1");
        }
        other => return Err(format!("expected PayloadTooLarge, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn parse_event_round_trips_budgeted_run_admission() -> crate::test_assertions::TestResult {
    let budget = AggregateResourceBudget {
        max_steps_executable: 11,
        max_action_tickets: 7,
        max_parallel_in_flight: 3,
        max_retries_per_action: 2,
        max_gather_pages: 5,
        max_gather_items: 6,
        max_for_each_iterations: 9,
        max_together_branches: 4,
        max_repeat_attempts: 8,
        max_run_time_seconds: 3600,
        max_result_bytes: 1024,
        max_total_slots_written: 64,
        max_timer_entries: 12,
        max_trace_events: 100,
        max_queue_depth: 16,
        max_journal_batch_bytes: 4096,
        max_ipc_payload_bytes: 2048,
        max_blob_bytes: 8192,
        max_input_bytes: 512,
        max_step_budget_per_tick: 1000,
        max_transitions_per_tick: 50,
        max_open_gates: 2,
        max_signal_subscriptions: 3,
        max_incident_emissions: 4,
        max_transitions: 500,
        max_journal_bytes_total: 65536,
        max_value_store_entries: 128,
        max_cost_units: 9000,
    };
    let event = JournalEvent::RunAdmissionBudget {
        run: RunId::new(77),
        seq: EventSeq::new(1),
        artifact_digest: WorkflowDigest::from_bytes([0xAB; 32]),
        input_digest: RunInputBinding::Digest(WorkflowDigest::from_bytes([0xCD; 32])),
        policy_pin: RunPolicyPin::Pinned(WorkflowDigest::from_bytes([0xEF; 32])),
        granted_capabilities: CapabilitySet::empty(),
        policy: RuntimePolicy::Strict,
        budget,
    };
    check_assert_eq!(event.record_kind().id(), 47);
    check_assert_eq!(event.run_id(), RunId::new(77));
    check_assert_eq!(event.seq(), EventSeq::new(1));
    check_condition!(event.is_valid());
    check_assert_eq!(event.attempt(), None);
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        event.record_kind(),
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let parsed = parse_event(&bytes)?;
    match parsed {
        JournalEvent::RunAdmissionBudget {
            run,
            seq,
            artifact_digest,
            input_digest,
            policy_pin,
            policy,
            budget: parsed_budget,
            ..
        } => {
            check_assert_eq!(run, RunId::new(77));
            check_assert_eq!(seq, EventSeq::new(1));
            check_assert_eq!(artifact_digest, WorkflowDigest::from_bytes([0xAB; 32]));
            check_assert_eq!(
                input_digest,
                RunInputBinding::Digest(WorkflowDigest::from_bytes([0xCD; 32]))
            );
            check_assert_eq!(
                policy_pin,
                RunPolicyPin::Pinned(WorkflowDigest::from_bytes([0xEF; 32]))
            );
            check_assert_eq!(policy, RuntimePolicy::Strict);
            check_assert_eq!(parsed_budget, budget);
        }
        other => return Err(format!("expected RunAdmissionBudget, got {other:?}").into()),
    }
    Ok(())
}
