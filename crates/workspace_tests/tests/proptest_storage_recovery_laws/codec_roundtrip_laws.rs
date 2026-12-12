//! `JournalEvent` & `RunSnapshot` codec exact roundtrip laws (block 2).

use proptest::prelude::*;

use vb_storage::codec::{
    decode_journal_event, decode_record, decode_record_header, encode_record,
};
use vb_storage::constants::{
    MAGIC_JOURNAL_EVENT, MAGIC_SNAPSHOT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES, MAX_SNAPSHOT_BYTES,
    RECORD_HEADER_BYTES,
};
use vb_storage::recovery::RunSnapshot;
use vb_storage::{JournalEvent, RecordKind};

use super::strategies::{arb_journal_event, arb_run_snapshot};

// ---------------------------------------------------------------------------
// 2. JournalEvent & RunSnapshot Codec Exact Roundtrip Laws
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn journal_event_codec_exact_roundtrip(event in arb_journal_event()) {
        prop_assert!(event.is_valid());

        let encoded_res = encode_record(
            MAGIC_JOURNAL_EVENT,
            event.record_kind(),
            event.seq().get(),
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        prop_assert!(encoded_res.is_ok());
        let Ok(encoded) = encoded_res else {
            return Ok(());
        };

        prop_assert!(encoded.len() > RECORD_HEADER_BYTES);

        let header_res = decode_record_header(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        prop_assert!(header_res.is_ok());
        let Ok(header) = header_res else {
            return Ok(());
        };
        prop_assert_eq!(header.magic, MAGIC_JOURNAL_EVENT);
        prop_assert_eq!(header.record_kind, event.record_kind().id());
        prop_assert_eq!(header.sequence, event.seq().get());
        prop_assert_eq!(
            usize::try_from(header.payload_len).ok(),
            encoded.len().checked_sub(RECORD_HEADER_BYTES),
        );

        let decoded_res = decode_journal_event(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        prop_assert!(decoded_res.is_ok());
        let Ok((envelope, decoded)) = decoded_res else {
            return Ok(());
        };
        prop_assert_eq!(envelope.magic, MAGIC_JOURNAL_EVENT);
        prop_assert_eq!(envelope.record_kind, event.record_kind().id());
        prop_assert_eq!(envelope.sequence, event.seq().get());
        prop_assert_eq!(&decoded, &event);

        let generic_res = decode_record::<JournalEvent>(
            &encoded,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        prop_assert!(generic_res.is_ok());
        if let Ok((generic_env, generic_decoded)) = generic_res {
            prop_assert_eq!(generic_env, envelope);
            prop_assert_eq!(generic_decoded, event);
        }
    }

    #[test]
    fn run_snapshot_codec_exact_roundtrip(snapshot in arb_run_snapshot()) {
        let encoded_res = encode_record(
            MAGIC_SNAPSHOT,
            RecordKind::Snapshot,
            snapshot.seq.get(),
            &snapshot,
            MAX_SNAPSHOT_BYTES,
        );
        prop_assert!(encoded_res.is_ok());
        let Ok(encoded) = encoded_res else {
            return Ok(());
        };

        prop_assert!(encoded.len() > RECORD_HEADER_BYTES);

        let header_res = decode_record_header(&encoded, MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES);
        prop_assert!(header_res.is_ok());
        let Ok(header) = header_res else {
            return Ok(());
        };
        prop_assert_eq!(header.magic, MAGIC_SNAPSHOT);
        prop_assert_eq!(header.record_kind, RecordKind::Snapshot.id());
        prop_assert_eq!(header.sequence, snapshot.seq.get());

        let decoded_res =
            decode_record::<RunSnapshot>(&encoded, MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES);
        prop_assert!(decoded_res.is_ok());
        let Ok((envelope, decoded)) = decoded_res else {
            return Ok(());
        };
        prop_assert_eq!(envelope.magic, MAGIC_SNAPSHOT);
        prop_assert_eq!(envelope.record_kind, RecordKind::Snapshot.id());
        prop_assert_eq!(envelope.sequence, snapshot.seq.get());
        prop_assert_eq!(decoded, snapshot);
    }
}