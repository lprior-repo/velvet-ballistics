//! Key encoding order preservation and decoding laws (block 1).

use proptest::prelude::*;

use vb_core::RunId;
use vb_storage::keys::{
    decode_run_event_key, decode_storage_key, journal_key, run_event_key, run_header_key,
    run_snapshot_key,
};
use vb_storage::{EventSeq, JournalError, StorageKey};

use super::strategies::{arb_valid_run_raw, arb_valid_seq_raw};

// ---------------------------------------------------------------------------
// 1. Key Encoding Order Preservation & Roundtrip Laws
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn run_event_key_preserves_strict_lexicographical_order(
        run_a in arb_valid_run_raw(),
        seq_a in arb_valid_seq_raw(),
        run_b in arb_valid_run_raw(),
        seq_b in arb_valid_seq_raw(),
    ) {
        let ra = RunId::new(run_a);
        let sa = EventSeq::new(seq_a);
        let rb = RunId::new(run_b);
        let sb = EventSeq::new(seq_b);

        let key_a_res = run_event_key(ra, sa);
        let key_b_res = run_event_key(rb, sb);
        prop_assert!(key_a_res.is_ok());
        prop_assert!(key_b_res.is_ok());
        let (Ok(key_a), Ok(key_b)) = (key_a_res, key_b_res) else {
            return Ok(());
        };

        prop_assert_eq!(key_a.cmp(&key_b), (run_a, seq_a).cmp(&(run_b, seq_b)));
        prop_assert_eq!(journal_key(ra, sa).ok(), Some(key_a));
        prop_assert_eq!(
            decode_storage_key(&key_a),
            Ok(StorageKey::RunEvent { run: ra, seq: sa }),
        );
        prop_assert_eq!(decode_run_event_key(&key_a, ra).ok(), Some((ra, sa)));
    }

    #[test]
    fn run_snapshot_key_preserves_strict_lexicographical_order(
        run_a in arb_valid_run_raw(),
        seq_a in arb_valid_seq_raw(),
        run_b in arb_valid_run_raw(),
        seq_b in arb_valid_seq_raw(),
    ) {
        let ra = RunId::new(run_a);
        let sa = EventSeq::new(seq_a);
        let rb = RunId::new(run_b);
        let sb = EventSeq::new(seq_b);

        let key_a_res = run_snapshot_key(ra, sa);
        let key_b_res = run_snapshot_key(rb, sb);
        prop_assert!(key_a_res.is_ok());
        prop_assert!(key_b_res.is_ok());
        let (Ok(key_a), Ok(key_b)) = (key_a_res, key_b_res) else {
            return Ok(());
        };

        prop_assert_eq!(key_a.cmp(&key_b), (run_a, seq_a).cmp(&(run_b, seq_b)));
        prop_assert_eq!(
            decode_storage_key(&key_a),
            Ok(StorageKey::RunSnapshot { run: ra, seq: sa }),
        );
    }

    #[test]
    fn run_header_key_preserves_strict_lexicographical_order(
        run_a in arb_valid_run_raw(),
        run_b in arb_valid_run_raw(),
    ) {
        let ra = RunId::new(run_a);
        let rb = RunId::new(run_b);

        let key_a_res = run_header_key(ra);
        let key_b_res = run_header_key(rb);
        prop_assert!(key_a_res.is_ok());
        prop_assert!(key_b_res.is_ok());
        let (Ok(key_a), Ok(key_b)) = (key_a_res, key_b_res) else {
            return Ok(());
        };

        prop_assert_eq!(key_a.cmp(&key_b), run_a.cmp(&run_b));
        prop_assert_eq!(
            decode_storage_key(&key_a),
            Ok(StorageKey::RunHeader { run: ra }),
        );
    }

    #[test]
    fn key_prefixes_are_strictly_ordered_and_sentinels_rejected(
        run_raw in arb_valid_run_raw(),
        seq_raw in arb_valid_seq_raw(),
    ) {
        let run = RunId::new(run_raw);
        let seq = EventSeq::new(seq_raw);

        let header_res = run_header_key(run);
        let event_res = run_event_key(run, seq);
        let snap_res = run_snapshot_key(run, seq);
        prop_assert!(header_res.is_ok());
        prop_assert!(event_res.is_ok());
        prop_assert!(snap_res.is_ok());
        let (Ok(header_key), Ok(event_key), Ok(snap_key)) = (header_res, event_res, snap_res) else {
            return Ok(());
        };

        prop_assert!(header_key.as_slice() < event_key.as_slice());
        prop_assert!(event_key.as_slice() < snap_key.as_slice());

        // Zero RunId and u64::MAX EventSeq sentinels must fail closed.
        let zero_run = RunId::new(0);
        let max_seq = EventSeq::new(u64::MAX);
        let rejected = matches!(
            run_header_key(zero_run),
            Err(JournalError::InvalidRunId { run: r }) if r == zero_run
        );
        prop_assert!(rejected);
        let rejected = matches!(
            run_event_key(zero_run, seq),
            Err(JournalError::InvalidRunId { run: r }) if r == zero_run
        );
        prop_assert!(rejected);
        let rejected = matches!(
            run_snapshot_key(zero_run, seq),
            Err(JournalError::InvalidRunId { run: r }) if r == zero_run
        );
        prop_assert!(rejected);
        prop_assert!(matches!(
            run_event_key(run, max_seq),
            Err(JournalError::SequenceOverflow)
        ));
        prop_assert!(matches!(
            run_snapshot_key(run, max_seq),
            Err(JournalError::SequenceOverflow)
        ));
    }
}
