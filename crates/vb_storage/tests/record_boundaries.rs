#![forbid(unsafe_code)]
//! Exercise the production wire codec without a database or a mock decoder.
use proptest::prelude::*;
use vb_core::{RunId, WorkflowDigest};
use vb_storage::codec::{decode_record, decode_record_header, encode_record, encode_record_header};
use vb_storage::constants::{
    CURRENT_SCHEMA_VERSION, MAGIC_JOURNAL_EVENT as MAGIC, RECORD_HEADER_BYTES as HEADER,
};
use vb_storage::{EventSeq, JournalError, JournalEvent};

fn event(run: u64, seq: u64, id: [u8; 32]) -> JournalEvent {
    JournalEvent::RunAccepted {
        run: RunId::new(run),
        seq: EventSeq::new(seq),
        workflow: WorkflowDigest::from_bytes(id),
    }
}

fn fail(e: impl std::fmt::Debug) -> TestCaseError {
    TestCaseError::fail(format!("{e:?}"))
}

fn sequence() -> impl Strategy<Value = u64> {
    prop_oneof![
        Just(0),
        Just(u64::MAX - 1),
        Just(127),
        Just(128),
        0u64..u64::MAX
    ]
}

proptest! {
    #[test]
    fn reserved_identifiers_are_rejected_inside_valid_frames(
        run in 1u64..=u64::MAX,
        seq in sequence(),
        id in any::<[u8;32]>(),
    ) {
        for (owner, number) in [(0, seq), (run, u64::MAX), (0, u64::MAX)] {
            let value = event(owner, number, id);
            let bytes = encode_record(MAGIC, value.record_kind(), number, &value, u32::MAX)
                .map_err(fail)?;
            let header = decode_record_header(&bytes, MAGIC, u32::MAX).map_err(fail)?;
            prop_assert_eq!(header.sequence, number);
            let decoded = decode_record::<JournalEvent>(&bytes, MAGIC, u32::MAX);
            prop_assert!(matches!(decoded, Err(JournalError::InvalidEvent)));
        }
    }

    #[test]
    fn accepted_rows_preserve_fields_at_exact_limit(
        run in 1u64..=u64::MAX,
        seq in sequence(),
        id in any::<[u8;32]>(),
    ) {
        let value = event(run, seq, id);
        let kind = value.record_kind();
        let body = postcard::to_allocvec(&value).map_err(fail)?;
        let size = u32::try_from(body.len()).map_err(fail)?;
        let bytes = encode_record(MAGIC, kind, seq, &value, size).map_err(fail)?;
        prop_assert_eq!(bytes.len().checked_sub(HEADER), Some(body.len()));
        prop_assert_eq!(bytes.get(HEADER..), Some(body.as_slice()));
        let header = decode_record_header(&bytes, MAGIC, size).map_err(fail)?;
        prop_assert_eq!(header.sequence, seq);
        prop_assert_eq!(header.record_kind, kind.id());
        prop_assert_eq!(header.payload_len, size);
        prop_assert_eq!(header.schema_version, CURRENT_SCHEMA_VERSION);
        let (envelope, decoded) =
            decode_record::<JournalEvent>(&bytes, MAGIC, size).map_err(fail)?;
        prop_assert_eq!(envelope.sequence, seq);
        prop_assert_eq!(envelope.magic, MAGIC);
        prop_assert_eq!(envelope.record_kind, kind.id());
        prop_assert_eq!(envelope.schema_version, CURRENT_SCHEMA_VERSION);
        prop_assert_eq!(&decoded, &value);
        let limit = size.checked_sub(1).ok_or_else(|| fail("empty event"))?;
        let too_large =
            |e| matches!(e,JournalError::PayloadTooLarge{len,max} if len==size && max==limit);
        prop_assert!(encode_record(MAGIC, kind, seq, &value, limit).is_err_and(too_large));
        prop_assert!(decode_record::<JournalEvent>(&bytes, MAGIC, limit).is_err_and(too_large));
    }

    #[test]
    fn every_short_prefix_and_extra_suffix_is_refused(
        run in 1u64..=u64::MAX,
        seq in sequence(),
        suffix in prop::collection::vec(any::<u8>(), 1..32),
    ) {
        let value = event(run, seq, [91; 32]);
        let mut bytes =
            encode_record(MAGIC, value.record_kind(), seq, &value, u32::MAX).map_err(fail)?;
        for end in 0..bytes.len() {
            let short = bytes.get(..end).ok_or_else(|| fail(end))?;
            let result = decode_record::<JournalEvent>(short, MAGIC, u32::MAX);
            prop_assert!(
                matches!(result, Err(JournalError::UnexpectedEof)),
                "assertion failed: short prefix {end} produced {result:?}"
            );
        }
        let size = bytes.len();
        bytes.extend_from_slice(&suffix);
        let result = decode_record::<JournalEvent>(&bytes, MAGIC, u32::MAX);
        prop_assert!(matches!(
            result,
            Err(JournalError::PostcardDecodeFailed(
                postcard::Error::DeserializeBadEncoding
            ))
        ));
        let original = bytes.get(..size).ok_or_else(|| fail(size))?;
        prop_assert_eq!(
            decode_record::<JournalEvent>(original, MAGIC, u32::MAX)
                .map_err(fail)?
                .1,
            value
        );
    }

    #[test]
    fn valid_frame_cannot_smuggle_a_second_event(
        run in 1u64..=u64::MAX,
        seq in sequence(),
        other in any::<u64>(),
    ) {
        let value = event(run, seq, [11; 32]);
        let mut body = postcard::to_allocvec(&value).map_err(fail)?;
        let second = event(other, seq.wrapping_add(1), [12; 32]);
        body.extend(postcard::to_allocvec(&second).map_err(fail)?);
        let size = u32::try_from(body.len()).map_err(fail)?;
        let mut framed = encode_record_header(MAGIC, value.record_kind(), seq, &body, size)
            .map_err(fail)?
            .to_vec();
        framed.extend(body);
        let header = decode_record_header(&framed, MAGIC, size).map_err(fail)?;
        prop_assert_eq!(header.payload_len, size);
        let result = decode_record::<JournalEvent>(&framed, MAGIC, size);
        prop_assert!(matches!(
            result,
            Err(JournalError::PostcardDecodeFailed(
                postcard::Error::DeserializeBadEncoding
            ))
        ));
    }
}
