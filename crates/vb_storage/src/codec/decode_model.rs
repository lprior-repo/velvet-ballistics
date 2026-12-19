use super::{decode_journal_event, decode_record, payload::CheckedHeader};
use crate::{
    JournalError, JournalEvent, RecordKind,
    binary::{write_digest, write_u16, write_u32, write_u64},
    constants::{
        CRC_OFFSET, CURRENT_SCHEMA_VERSION, MAGIC_JOURNAL_EVENT, RECORD_HEADER_BYTES,
        RECORD_HEADER_LEN,
    },
    test_assertions::TestResult,
    types::{EventSeq, RecordEnvelope},
};
use std::collections::BTreeSet;
use vb_core::{RunId, StepIdx};

const FAULTS: [&str; 18] = [
    "Short",
    "Magic",
    "Old",
    "Future",
    "Unknown",
    "Family",
    "Length",
    "Limit",
    "Crc",
    "Continuation",
    "Cut",
    "Extra",
    "Digest",
    "Wire",
    "Parity",
    "Remainder",
    "Invalid",
    "Sequence",
];

struct Input {
    bytes: Vec<u8>,
    limit: u32,
    envelope: RecordEnvelope,
    event: JournalEvent,
    payload: Vec<u8>,
}

fn input(pair: [&str; 2]) -> TestResult<Input> {
    let has = |name| pair.contains(&name);
    let event = JournalEvent::AskTimedOutEvent {
        run: RunId::new(74),
        seq: EventSeq::new(9),
        step: StepIdx::new(4),
        attempt: if has("Invalid") { 0 } else { 3 },
    };
    let mut payload = if has("Wire") {
        vec![0x80]
    } else {
        postcard::to_allocvec(&event)?
    };
    if has("Remainder") {
        payload.push(0);
    }
    let kind = if has("Unknown") {
        u16::MAX
    } else if has("Family") {
        RecordKind::Blob.id()
    } else if has("Continuation") {
        RecordKind::RunContinuation.id()
    } else if has("Parity") {
        RecordKind::AskAnswered.id()
    } else {
        RecordKind::AskTimedOut.id()
    };
    let sequence = if has("Sequence") { 10 } else { 9 };
    let envelope = RecordEnvelope {
        magic: MAGIC_JOURNAL_EVENT,
        schema_version: CURRENT_SCHEMA_VERSION,
        record_kind: kind,
        sequence,
    };
    let len = u32::try_from(payload.len())?;
    let limit = if has("Limit") { 0 } else { len };
    let mut bytes = vec![0; RECORD_HEADER_BYTES];
    write_u32(
        &mut bytes,
        0,
        if has("Magic") { 0 } else { MAGIC_JOURNAL_EVENT },
    )?;
    write_u16(
        &mut bytes,
        4,
        if has("Old") {
            0
        } else if has("Future") {
            u16::MAX
        } else {
            CURRENT_SCHEMA_VERSION
        },
    )?;
    write_u16(&mut bytes, 6, kind)?;
    write_u32(
        &mut bytes,
        8,
        if has("Length") { 0 } else { RECORD_HEADER_LEN },
    )?;
    write_u32(&mut bytes, 12, len)?;
    write_u64(&mut bytes, 16, sequence)?;
    let mut digest = *blake3::hash(&payload).as_bytes();
    *digest.last_mut().ok_or("empty digest")? ^= u8::from(has("Digest"));
    write_digest(&mut bytes, &digest)?;
    let crc = crc32c::crc32c(bytes.get(..CRC_OFFSET).ok_or("short prefix")?);
    write_u32(&mut bytes, CRC_OFFSET, crc ^ u32::from(has("Crc")))?;
    bytes.extend_from_slice(&payload);
    if has("Cut") {
        bytes.pop().ok_or("empty record")?;
    }
    if has("Extra") {
        bytes.push(0);
    }
    if has("Short") {
        bytes.truncate(RECORD_HEADER_BYTES - 1);
    }
    Ok(Input {
        bytes,
        limit,
        envelope,
        event,
        payload,
    })
}

fn refusal(error: &JournalError, stage: &str, input: &Input) -> TestResult<&'static str> {
    use JournalError as E;
    Ok(match error {
        E::UnexpectedEof if stage == "Header" => "Short",
        E::BadMagic { found: 0 } => "Magic",
        E::MigrationRequired {
            from: 0,
            to: CURRENT_SCHEMA_VERSION,
        } => "Old",
        E::UnsupportedSchemaVersion { version: u16::MAX } => "Future",
        E::UnknownRecordKind { kind: u16::MAX } => "Unknown",
        E::RecordKindFamilyMismatch {
            magic: MAGIC_JOURNAL_EVENT,
            kind,
        } if *kind == RecordKind::Blob.id() => "Family",
        E::HeaderLengthMismatch { found: 0 } => "Length",
        E::PayloadTooLarge { len, max: 0 } if usize::try_from(*len)? == input.payload.len() => {
            "Limit"
        }
        E::HeaderChecksumMismatch => "Crc",
        E::InvalidEvent if stage == "Kind" => "Continuation",
        E::UnexpectedEof => "Cut",
        E::PostcardDecodeFailed(postcard::Error::DeserializeBadEncoding) if stage == "Payload" => {
            "Extra"
        }
        E::PayloadDigestMismatch => "Digest",
        E::PostcardDecodeFailed(postcard::Error::DeserializeUnexpectedEnd) => "Wire",
        E::RecordKindPayloadMismatch {
            envelope_kind,
            payload_kind,
        } if *envelope_kind == RecordKind::AskAnswered.id()
            && *payload_kind == RecordKind::AskTimedOut.id() =>
        {
            "Parity"
        }
        E::PostcardDecodeFailed(postcard::Error::DeserializeBadEncoding) => "Remainder",
        E::InvalidEvent => "Invalid",
        E::ReplayEnvelopeSequenceMismatch {
            run,
            envelope_seq: 10,
            payload_seq: 9,
        } if *run == RunId::new(74) => "Sequence",
        other => return Err(format!("unexpected {stage} refusal: {other:?}").into()),
    })
}

fn replay(pair: [&str; 2], expected: &mut BTreeSet<&str>) -> TestResult {
    let input = input(pair)?;
    let bytes = input.bytes.as_slice();
    let mut edge = |stage: &str, result: &str, next: &str| -> TestResult {
        let [a, b] = pair;
        let row = format!("{a}|{b}|{stage}|{result}|{next}");
        check_condition!(expected.remove(row.as_str()), "unmodeled edge {row}");
        Ok(())
    };
    let event = decode_journal_event(bytes, MAGIC_JOURNAL_EVENT, input.limit);
    let record = decode_record::<JournalEvent>(bytes, MAGIC_JOURNAL_EVENT, input.limit);
    let stop = |stage: &str, error: &JournalError| -> TestResult<&'static str> {
        let reason = refusal(error, stage, &input)?;
        let propagated = event
            .as_ref()
            .err()
            .ok_or("journal accepted refused record")?;
        check_assert_eq!(refusal(propagated, stage, &input)?, reason, "{pair:?}");
        if stage != "Event" {
            let propagated = record
                .as_ref()
                .err()
                .ok_or("record accepted refused input")?;
            check_assert_eq!(refusal(propagated, stage, &input)?, reason, "{pair:?}");
        }
        Ok(reason)
    };
    let checked = match CheckedHeader::parse(bytes, MAGIC_JOURNAL_EVENT, input.limit) {
        Ok(checked) => checked,
        Err(e) => return edge("Header", stop("Header", &e)?, "Done"),
    };
    let header = checked.header();
    check_assert_eq!(header.record_kind, input.envelope.record_kind);
    check_assert_eq!(header.sequence, input.envelope.sequence);
    check_assert_eq!(usize::try_from(header.payload_len)?, input.payload.len());
    edge("Header", "Ok", "Kind")?;
    if header.record_kind == RecordKind::RunContinuation.id() {
        let err = record.as_ref().err().ok_or("unbounded continuation")?;
        return edge("Kind", stop("Kind", err)?, "Done");
    }
    edge("Kind", "Ok", "Payload")?;
    match checked.into_payload() {
        Err(e) => return edge("Payload", stop("Payload", &e)?, "Done"),
        Ok((env, payload)) => {
            check_assert_eq!(env, input.envelope);
            check_assert_eq!(payload, input.payload.as_slice());
        }
    }
    edge("Payload", "Ok", "Record")?;
    match &record {
        Err(e) => return edge("Record", stop("Record", e)?, "Done"),
        Ok((env, value)) => {
            check_assert_eq!(*env, input.envelope);
            check_assert_eq!(*value, input.event);
        }
    }
    edge("Record", "Ok", "Event")?;
    match &event {
        Err(e) => edge("Event", stop("Event", e)?, "Done"),
        Ok((env, value)) => {
            check_assert_eq!(*env, input.envelope);
            check_assert_eq!(*value, input.event);
            edge("Event", "Ok", "Done")
        }
    }
}

#[test]
fn journal_decode_replays_tlc_fault_pairs() -> TestResult {
    let rows = include_str!("../../tests/fixtures/journal_decode.txt");
    let mut expected = rows.lines().collect::<BTreeSet<_>>();
    check_assert_eq!(expected.len(), rows.lines().count());
    replay(["Clean", "Clean"], &mut expected)?;
    let exclusive: &[&[&str]] = &[
        &["Old", "Future"],
        &["Unknown", "Family", "Continuation", "Parity"],
        &["Cut", "Extra"],
        &["Wire", "Remainder", "Invalid"],
    ];
    for (i, &a) in FAULTS.iter().enumerate() {
        for &b in FAULTS.iter().skip(i) {
            if a != b
                && exclusive
                    .iter()
                    .any(|group| group.contains(&a) && group.contains(&b))
            {
                continue;
            }
            replay([a, b], &mut expected).map_err(|e| format!("{a}|{b}: {e}"))?;
        }
    }
    check_condition!(expected.is_empty(), "unreplayed {expected:?}");
    Ok(())
}
