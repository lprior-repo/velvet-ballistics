use super::*;

// Keep the full serializer, CRC and digest in the native caller check. Kani
// verifies the independent length, limit and framing decisions symbolically.
#[test]
fn event_framing_matches_postcard_and_exact_limits() -> crate::test_assertions::TestResult {
    for raw in [0, 1, 2, 42, 127, 128, 16_383, 16_384, u64::MAX] {
        let run = RunId::new(raw);
        for sequence in [0, 1, 2, 7, u64::MAX] {
            let seq = EventSeq::new(sequence);
            for event in [
                JournalEvent::RunAccepted {
                    run,
                    seq,
                    workflow: codec_sample_digest(0),
                },
                JournalEvent::StepStarted {
                    run,
                    seq,
                    step: StepIdx::new(0),
                    attempt: 1,
                },
                JournalEvent::StepSucceeded {
                    run,
                    seq,
                    step: StepIdx::new(0),
                    output: SlotIdx::new(0),
                },
            ] {
                assert_event_frame(&event, sequence)?;
            }
        }
    }
    let accepted = |run, seq, byte| JournalEvent::RunAccepted {
        run: RunId::new(run),
        seq: EventSeq::new(seq),
        workflow: codec_sample_digest(byte),
    };
    assert_event_frame(&accepted(42, 7, 0xAA), 7)?;
    assert_event_frame(&accepted(1, 0, 0xAB), 0)?;
    let encode = |event: &JournalEvent| {
        encode_record(
            MAGIC_JOURNAL_EVENT,
            event.record_kind(),
            0,
            event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )
    };
    let first = encode(&accepted(1, 0, 0x11))?;
    check_assert_ne!(first, encode(&accepted(2, 0, 0x22))?);
    check_assert_ne!(first, encode(&accepted(1, 0, 0x22))?);
    Ok(())
}

fn assert_event_frame(event: &JournalEvent, sequence: u64) -> crate::test_assertions::TestResult {
    let payload = postcard::to_allocvec(event).map_err(JournalError::Encode)?;
    let len = u32::try_from(payload.len()).map_err(|_| JournalError::InvalidEvent)?;
    let kind = event.record_kind();
    let encode = |max| encode_record(MAGIC_JOURNAL_EVENT, kind, sequence, event, max);
    let bytes = encode(len)?;
    check_assert_eq!(bytes, encode(MAX_JOURNAL_EVENT_PAYLOAD_BYTES)?);
    let expected_len = RECORD_HEADER_BYTES
        .checked_add(payload.len())
        .ok_or("frame length overflow")?;
    check_assert_eq!(bytes.len(), expected_len);
    check_assert_eq!(bytes.get(RECORD_HEADER_BYTES..), Some(payload.as_slice()));
    let header = decode_record_header(&bytes, MAGIC_JOURNAL_EVENT, len)?;
    check_assert_eq!(header.record_kind, kind.id());
    check_assert_eq!(header.sequence, sequence);
    check_assert_eq!(header.payload_len, len);
    check_assert_eq!(header.payload_digest, *blake3::hash(&payload).as_bytes());
    for limit in [0, len.saturating_sub(1)] {
        check_condition!(
            matches!(encode(limit), Err(JournalError::PayloadTooLarge { len: actual, max })
            if actual == len && max == limit)
        );
    }
    Ok(())
}
