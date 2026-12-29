#[test]
fn stable_schema_one_step_succeeded_payload_under_slot_written_envelope_is_rejected()
-> crate::test_assertions::TestResult {
    let event = JournalEvent::StepSucceeded {
        run: RunId::new(501),
        seq: EventSeq::new(1),
        step: StepIdx::new(2),
        output: SlotIdx::new(3),
    };
    assert_stable_payload_kind_mismatch(&event, RecordKind::SlotWritten, RecordKind::StepSucceeded)
}

#[test]
fn stable_schema_one_slot_written_payload_under_step_succeeded_envelope_is_rejected()
-> crate::test_assertions::TestResult {
    let event = JournalEvent::SlotWrittenEvent {
        run: RunId::new(502),
        seq: EventSeq::new(2),
        slot: SlotIdx::new(3),
        value: None,
        extra: None,
        attempt: 1,
    };
    assert_stable_payload_kind_mismatch(&event, RecordKind::StepSucceeded, RecordKind::SlotWritten)
}

#[test]
fn stable_schema_one_action_ticket_payload_under_legacy_action_scheduled_envelope_is_rejected()
-> crate::test_assertions::TestResult {
    let run = RunId::new(503);
    let ticket = codec_action_ticket(run, StepIdx::new(4), ActionId::new(9));
    let event = JournalEvent::ActionScheduledTicket {
        run,
        seq: EventSeq::new(3),
        ticket,
        input: SlotIdx::new(1),
        output: SlotIdx::new(2),
        action_abi_digest: codec_sample_digest(0xA2),
    };
    assert_stable_payload_kind_mismatch(
        &event,
        RecordKind::ActionScheduled,
        RecordKind::ActionScheduledTicket,
    )
}

#[test]
fn stable_schema_one_action_envelope_payload_under_legacy_action_completed_envelope_is_rejected()
-> crate::test_assertions::TestResult {
    let run = RunId::new(504);
    let ticket = codec_action_ticket(run, StepIdx::new(5), ActionId::new(10));
    let value = postcard::to_allocvec(&SlotValue::Bool(true)).map_err(JournalError::Encode)?;
    let encoded_len = u32::try_from(value.len()).map_err(|_| JournalError::PayloadTooLarge {
        len: u32::MAX,
        max: MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    })?;
    let event = JournalEvent::ActionCompletedEnvelope {
        run,
        seq: EventSeq::new(4),
        ticket,
        output: SlotIdx::new(2),
        outcome: DurableActionOutcome::Ready,
        value: value.clone(),
        encoded_len,
        taint: Taint::Clean,
        value_digest: *blake3::hash(&value).as_bytes(),
        action_abi_digest: codec_sample_digest(0xA3),
    };
    assert_stable_payload_kind_mismatch(
        &event,
        RecordKind::ActionCompleted,
        RecordKind::ActionCompletedEnvelope,
    )
}

#[test]
fn kind_32_envelope_rejects_kind_34_payload() -> crate::test_assertions::TestResult {
    let run = RunId::new(505);
    let ticket = codec_action_ticket(run, StepIdx::new(6), ActionId::new(11));
    let event = JournalEvent::ActionScheduledTicket {
        run,
        seq: EventSeq::new(5),
        ticket,
        input: SlotIdx::new(1),
        output: SlotIdx::new(2),
        action_abi_digest: codec_sample_digest(0xA4),
    };
    assert_stable_payload_kind_mismatch(
        &event,
        RecordKind::ActionAbandoned,
        RecordKind::ActionScheduledTicket,
    )
}

#[test]
fn action_ticket_kinds_have_pinned_wire_payloads() -> crate::test_assertions::TestResult {
    let run = RunId::new(506);
    let ticket = codec_action_ticket(run, StepIdx::new(7), ActionId::new(12));
    let value = postcard::to_allocvec(&SlotValue::Bool(true))?;
    let abandoned = JournalEvent::ActionAbandoned {
        run,
        seq: EventSeq::new(6),
        ticket,
    };
    let scheduled = JournalEvent::ActionScheduledTicket {
        run,
        seq: EventSeq::new(7),
        ticket,
        input: SlotIdx::new(1),
        output: SlotIdx::new(2),
        action_abi_digest: codec_sample_digest(0xA5),
    };
    let completed = JournalEvent::ActionCompletedEnvelope {
        run,
        seq: EventSeq::new(8),
        ticket,
        output: SlotIdx::new(2),
        outcome: DurableActionOutcome::Ready,
        encoded_len: u32::try_from(value.len())?,
        value_digest: *blake3::hash(&value).as_bytes(),
        value,
        taint: Taint::Clean,
        action_abi_digest: codec_sample_digest(0xA5),
    };
    for (kind, event) in [
        (RecordKind::ActionAbandoned, abandoned),
        (RecordKind::ActionScheduledTicket, scheduled),
        (RecordKind::ActionCompletedEnvelope, completed),
    ] {
        let actual = postcard::to_allocvec(&event)?;
        let (legacy, current) = ticket_wire_pair(kind);
        let expected = current.as_slice();
        check_assert_eq!(kind.id(), event.record_kind().id());
        check_assert_eq!(actual.as_slice(), expected);
        check_legacy_ticket(kind, &event, &legacy)?;
    }
    Ok(())
}

// Postcard: stable tag, run 506, event sequence, then ticket run, step,
// sequence, action, attempts, varint idempotency key and capacity. Only the
// current layout adds a fencing token between capacity and the event tail.
fn ticket_wire_pair(kind: RecordKind) -> (Vec<u8>, Vec<u8>) {
    const TICKET: &[u8] = &[
        250, 3, 7, 7, 12, 1, 1, 252, 246, 244, 202, 141, 128, 224, 254, 175, 249, 130, 252, 215,
        186, 158, 213, 173, 243, 1, 2,
    ];
    const VALUE_HASH: &[u8] = &[
        32, 34, 236, 157, 87, 27, 167, 116, 207, 158, 131, 208, 25, 73, 98, 245, 209, 227, 170, 26,
        72, 212, 134, 166, 126, 39, 98, 166, 199, 149, 144, 21,
    ];
    let (head, tail): ([u8; 4], Vec<u8>) = match kind {
        RecordKind::ActionAbandoned => ([32, 250, 3, 6], vec![]),
        RecordKind::ActionScheduledTicket => ([34, 250, 3, 7], [&[1, 2][..], &[165; 32]].concat()),
        RecordKind::ActionCompletedEnvelope => (
            [35, 250, 3, 8],
            [&[2, 0, 2, 1, 1, 2, 0][..], VALUE_HASH, &[165; 32]].concat(),
        ),
        _ => unreachable!(),
    };
    (
        [&head[..], TICKET, &tail].concat(),
        [&head[..], TICKET, &[0], &tail].concat(),
    )
}

fn check_legacy_ticket(
    kind: RecordKind,
    event: &JournalEvent,
    payload: &[u8],
) -> crate::test_assertions::TestResult {
    let decode = |kind, bytes: &[u8]| {
        let record = encode_schema_one_payload_bytes(bytes, kind, event.seq())?;
        decode_record::<JournalEvent>(
            &record,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )
    };
    check_condition!(postcard::take_from_bytes::<JournalEvent>(payload).is_err());
    let (envelope, decoded) = decode(kind, payload)?;
    check_assert_eq!(envelope.record_kind, kind.id());
    check_assert_eq!(&decoded, event);
    // Recompute framing and checksum for each malformed body to reach the codec.
    for end in 0..payload.len() {
        let prefix = payload.get(..end).ok_or("invalid legacy ticket prefix")?;
        check_condition!(decode(kind, prefix).is_err());
    }
    for other in [
        RecordKind::ActionAbandoned,
        RecordKind::ActionScheduledTicket,
        RecordKind::ActionCompletedEnvelope,
        RecordKind::StepSucceeded,
    ] {
        if other != kind {
            check_condition!(decode(other, payload).is_err());
        }
    }
    Ok(())
}
