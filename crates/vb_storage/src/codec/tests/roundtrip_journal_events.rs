#[test]
fn encode_decode_roundtrip_journal_event_run_accepted() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunAccepted {
        run: RunId::new(42),
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([0xAA; DIGEST_BYTES]),
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let (envelope, decoded_event) = decode_record::<JournalEvent>(
        &bytes,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    check_assert_eq!(envelope.magic, MAGIC_JOURNAL_EVENT);
    check_assert_eq!(envelope.record_kind, RecordKind::RunAccepted.id());
    check_assert_eq!(envelope.sequence, 0);
    check_assert_eq!(decoded_event, event);
    Ok(())
}

#[test]
fn encode_decode_roundtrip_journal_event_tenant_admission() -> crate::test_assertions::TestResult {
    let event = JournalEvent::TenantAdmissionEvent {
        run: RunId::new(42),
        seq: EventSeq::new(3),
        tenant: vb_core::ids::TenantId::new(7),
        cost_units: 10,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::TenantAdmission,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let (envelope, decoded_event) = decode_record::<JournalEvent>(
        &bytes,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    check_assert_eq!(envelope.magic, MAGIC_JOURNAL_EVENT);
    check_assert_eq!(envelope.record_kind, RecordKind::TenantAdmission.id());
    check_assert_eq!(envelope.sequence, 3);
    check_assert_eq!(decoded_event, event);
    check_assert_eq!(decoded_event.record_kind(), RecordKind::TenantAdmission);
    check_condition!(decoded_event.is_valid());
    Ok(())
}

#[test]
fn encode_decode_roundtrip_journal_event_step_started() -> crate::test_assertions::TestResult {
    let event = JournalEvent::StepStarted {
        run: RunId::new(100),
        seq: EventSeq::new(1),
        step: StepIdx::new(5),
        attempt: 1,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::StepStarted,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let (_, decoded) = decode_record::<JournalEvent>(
        &bytes,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    check_assert_eq!(decoded, event);
    Ok(())
}

#[test]
fn encode_decode_roundtrip_journal_event_run_finished() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunFinished {
        run: RunId::new(7),
        seq: EventSeq::new(99),
        result: SlotIdx::new(3),
        attempt: 1,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunFinished,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let (_, decoded) = decode_record::<JournalEvent>(
        &bytes,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    check_assert_eq!(decoded, event);
    Ok(())
}

#[test]
fn encode_decode_roundtrip_journal_event_slot_written_with_value()
-> crate::test_assertions::TestResult {
    let slot_bytes =
        postcard::to_allocvec(&vb_core::SlotValue::Bool(true)).map_err(JournalError::Encode)?;
    let event = JournalEvent::SlotWrittenEvent {
        run: RunId::new(10),
        seq: EventSeq::new(3),
        slot: SlotIdx::new(0),
        value: Some(slot_bytes),
        extra: None,
        attempt: 1,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::SlotWritten,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let (_, decoded) = decode_record::<JournalEvent>(
        &bytes,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    check_assert_eq!(decoded, event);
    Ok(())
}

#[test]
fn encode_decode_roundtrip_journal_event_run_cancelled() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunCancelled {
        run: RunId::new(55),
        seq: EventSeq::new(2),
        attempt: 1,
        reason: None,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunCancelled,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let (_, decoded) = decode_record::<JournalEvent>(
        &bytes,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    check_assert_eq!(decoded, event);
    Ok(())
}

#[test]
fn encode_decode_roundtrip_journal_event_run_cancelled_with_reason()
-> crate::test_assertions::TestResult {
    let event = JournalEvent::RunCancelled {
        run: RunId::new(56),
        seq: EventSeq::new(3),
        attempt: 1,
        reason: Some("user request".to_string()),
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunCancelled,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let (_, decoded) = decode_record::<JournalEvent>(
        &bytes,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    check_assert_eq!(decoded, event);
    Ok(())
}

#[test]
fn encode_decode_roundtrip_journal_event_action_failed() -> crate::test_assertions::TestResult {
    let event = JournalEvent::ActionFailedEvent {
        run: RunId::new(200),
        seq: EventSeq::new(3),
        step: StepIdx::new(2),
        action: vb_core::ActionId::new(99),
        attempt: 1,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::ActionFailed,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let (_, decoded) = decode_record::<JournalEvent>(
        &bytes,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    check_assert_eq!(decoded, event);
    Ok(())
}

#[test]
fn decode_journal_event_accepts_exact_ask_timed_out_kind() -> Result<(), JournalError> {
    let event = JournalEvent::AskTimedOutEvent {
        run: RunId::new(73),
        seq: EventSeq::new(8),
        step: StepIdx::new(3),
        attempt: 2,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::AskTimedOut,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let (_, decoded) =
        decode_journal_event(&bytes, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES)?;
    if decoded == event {
        Ok(())
    } else {
        Err(JournalError::InvalidEvent)
    }
}

#[test]
fn decode_journal_event_rejects_ask_timed_out_under_ask_answered_kind() -> Result<(), JournalError>
{
    let event = JournalEvent::AskTimedOutEvent {
        run: RunId::new(74),
        seq: EventSeq::new(9),
        step: StepIdx::new(4),
        attempt: 3,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::AskAnswered,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    match decode_journal_event(&bytes, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES) {
        Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind,
            payload_kind,
        }) if envelope_kind == RecordKind::AskAnswered.id()
            && payload_kind == RecordKind::AskTimedOut.id() =>
        {
            Ok(())
        }
        Ok(_) | Err(_) => Err(JournalError::InvalidEvent),
    }
}

#[test]
fn decode_record_journal_event_rejects_ask_answered_envelope_with_ask_timed_out_payload()
-> crate::test_assertions::TestResult {
    let event = JournalEvent::AskTimedOutEvent {
        run: RunId::new(91),
        seq: EventSeq::new(11),
        step: StepIdx::new(5),
        attempt: 1,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::AskAnswered,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    match decode_record::<JournalEvent>(
        &bytes,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    ) {
        Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind,
            payload_kind,
        }) if envelope_kind == RecordKind::AskAnswered.id()
            && payload_kind == RecordKind::AskTimedOut.id() =>
        {
            Ok(())
        }
        other => Err(format!(
            "decode_record::<JournalEvent> must reject AskAnswered(18) envelope \
             carrying AskTimedOut payload, got {other:?}"
        )
        .into()),
    }
}

#[test]
fn decode_record_journal_event_rejects_ask_timed_out_envelope_with_ask_answered_payload()
-> crate::test_assertions::TestResult {
    let event = JournalEvent::AskAnsweredEvent {
        run: RunId::new(92),
        seq: EventSeq::new(12),
        step: StepIdx::new(6),
        attempt: 1,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::AskTimedOut,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    match decode_record::<JournalEvent>(
        &bytes,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    ) {
        Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind,
            payload_kind,
        }) if envelope_kind == RecordKind::AskTimedOut.id()
            && payload_kind == RecordKind::AskAnswered.id() =>
        {
            Ok(())
        }
        other => Err(format!(
            "decode_record::<JournalEvent> must reject AskTimedOut(29) envelope \
             carrying AskAnswered payload, got {other:?}"
        )
        .into()),
    }
}

#[test]
fn decode_journal_event_rejects_ask_timed_out_envelope_with_ask_answered_payload()
-> crate::test_assertions::TestResult {
    let event = JournalEvent::AskAnsweredEvent {
        run: RunId::new(93),
        seq: EventSeq::new(13),
        step: StepIdx::new(7),
        attempt: 1,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::AskTimedOut,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    match decode_journal_event(&bytes, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES) {
        Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind,
            payload_kind,
        }) if envelope_kind == RecordKind::AskTimedOut.id()
            && payload_kind == RecordKind::AskAnswered.id() =>
        {
            Ok(())
        }
        other => Err(format!(
            "decode_journal_event must reject AskTimedOut(29) envelope \
             carrying AskAnswered payload, got {other:?}"
        )
        .into()),
    }
}

#[test]
fn decode_record_journal_event_accepts_ask_timed_out_with_matching_kind()
-> crate::test_assertions::TestResult {
    let event = JournalEvent::AskTimedOutEvent {
        run: RunId::new(94),
        seq: EventSeq::new(14),
        step: StepIdx::new(8),
        attempt: 1,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::AskTimedOut,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let (envelope, decoded) = decode_record::<JournalEvent>(
        &bytes,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    check_assert_eq!(envelope.record_kind, RecordKind::AskTimedOut.id());
    check_assert_eq!(decoded, event);
    Ok(())
}

#[test]
fn run_budget_origin_round_trips_at_unused_kind_56() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunBudgetOriginEvent {
        run: RunId::new(95),
        seq: EventSeq::new(15),
        started_millis: 1_700_000_000_123,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunBudgetOrigin,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let (envelope, decoded) = decode_record::<JournalEvent>(
        &bytes,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    check_assert_eq!(envelope.record_kind, 56);
    check_assert_eq!(decoded, event);
    Ok(())
}

#[test]
fn suspension_deadline_round_trips_at_unused_kind_57() -> crate::test_assertions::TestResult {
    let event = JournalEvent::SuspensionDeadlineEvent {
        run: RunId::new(95),
        seq: EventSeq::new(15),
        step: StepIdx::new(3),
        attempt: 1,
        schedule_seq: EventSeq::new(16),
        deadline_unix_ms: 1_700_000_000_123,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::SuspensionDeadline,
        event.seq().get(),
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let (envelope, decoded) = decode_record::<JournalEvent>(
        &bytes,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    check_assert_eq!(envelope.record_kind, 57);
    check_assert_eq!(decoded, event);
    Ok(())
}

/// The new row leaves the payload bytes of the schedule rows as they were: tag, run,
/// sequence, step and attempt.
#[test]
fn schedule_rows_keep_the_bytes_of_journals_without_deadlines() -> crate::test_assertions::TestResult
{
    let (run, seq, step) = (RunId::new(9), EventSeq::new(8), StepIdx::new(1));
    for (bytes, event) in [
        (
            [16_u8, 9, 8, 1, 1],
            JournalEvent::WaitScheduledEvent {
                run,
                seq,
                step,
                attempt: 1,
            },
        ),
        (
            [17_u8, 9, 8, 1, 1],
            JournalEvent::AskScheduledEvent {
                run,
                seq,
                step,
                attempt: 1,
            },
        ),
    ] {
        check_assert_eq!(postcard::to_allocvec(&event)?, bytes.to_vec());
        check_assert_eq!(postcard::from_bytes::<JournalEvent>(&bytes)?, event);
    }
    Ok(())
}
