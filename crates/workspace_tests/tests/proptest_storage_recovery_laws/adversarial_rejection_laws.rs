//! Adversarial single-bit-flip, truncation & trailing-garbage rejection laws
//! (block 3).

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
// 3. Adversarial Single-Bit-Flip, Truncation & Trailing-Garbage Rejection
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn journal_event_single_bit_flip_always_rejected(
        event in arb_journal_event(),
        byte_seed in any::<usize>(),
        bit_idx in 0u8..8u8,
    ) {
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

        let offset_opt = byte_seed.checked_rem(encoded.len());
        prop_assert!(offset_opt.is_some());
        let Some(offset) = offset_opt else {
            return Ok(());
        };

        let mut flipped = encoded;
        let mask = 1u8.checked_shl(u32::from(bit_idx)).unwrap_or(1u8);
        if let Some(slot) = flipped.get_mut(offset) {
            *slot ^= mask;
        }

        prop_assert!(
            decode_journal_event(
                &flipped,
                MAGIC_JOURNAL_EVENT,
                MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
            )
            .is_err()
        );
        prop_assert!(
            decode_record::<JournalEvent>(
                &flipped,
                MAGIC_JOURNAL_EVENT,
                MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
            )
            .is_err()
        );
    }

    #[test]
    fn run_snapshot_single_bit_flip_always_rejected(
        snapshot in arb_run_snapshot(),
        byte_seed in any::<usize>(),
        bit_idx in 0u8..8u8,
    ) {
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

        let offset_opt = byte_seed.checked_rem(encoded.len());
        prop_assert!(offset_opt.is_some());
        let Some(offset) = offset_opt else {
            return Ok(());
        };

        let mut flipped = encoded;
        let mask = 1u8.checked_shl(u32::from(bit_idx)).unwrap_or(1u8);
        if let Some(slot) = flipped.get_mut(offset) {
            *slot ^= mask;
        }

        prop_assert!(
            decode_record::<RunSnapshot>(&flipped, MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES).is_err()
        );
    }

    #[test]
    fn journal_event_truncation_and_trailing_bytes_always_rejected(
        event in arb_journal_event(),
        cut_seed in any::<usize>(),
        trailing in prop::collection::vec(any::<u8>(), 1..=16),
    ) {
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

        let cut_opt = cut_seed.checked_rem(encoded.len());
        prop_assert!(cut_opt.is_some());
        let Some(cut) = cut_opt else {
            return Ok(());
        };

        let truncated_opt = encoded.get(..cut);
        prop_assert!(truncated_opt.is_some());
        let Some(truncated) = truncated_opt else {
            return Ok(());
        };

        prop_assert!(
            decode_journal_event(
                truncated,
                MAGIC_JOURNAL_EVENT,
                MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
            )
            .is_err()
        );
        if cut < RECORD_HEADER_BYTES {
            prop_assert!(
                decode_record_header(
                    truncated,
                    MAGIC_JOURNAL_EVENT,
                    MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
                )
                .is_err()
            );
        }

        let mut with_trailing = encoded;
        with_trailing.extend_from_slice(&trailing);
        prop_assert!(
            decode_journal_event(
                &with_trailing,
                MAGIC_JOURNAL_EVENT,
                MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
            )
            .is_err()
        );
    }

    #[test]
    fn run_snapshot_truncation_and_trailing_bytes_always_rejected(
        snapshot in arb_run_snapshot(),
        cut_seed in any::<usize>(),
        trailing in prop::collection::vec(any::<u8>(), 1..=16),
    ) {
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

        let cut_opt = cut_seed.checked_rem(encoded.len());
        prop_assert!(cut_opt.is_some());
        let Some(cut) = cut_opt else {
            return Ok(());
        };

        let truncated_opt = encoded.get(..cut);
        prop_assert!(truncated_opt.is_some());
        let Some(truncated) = truncated_opt else {
            return Ok(());
        };

        prop_assert!(
            decode_record::<RunSnapshot>(truncated, MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES).is_err()
        );
        if cut < RECORD_HEADER_BYTES {
            prop_assert!(
                decode_record_header(truncated, MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES).is_err()
            );
        }

        let mut with_trailing = encoded;
        with_trailing.extend_from_slice(&trailing);
        prop_assert!(
            decode_record::<RunSnapshot>(&with_trailing, MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES)
                .is_err()
        );
    }
}