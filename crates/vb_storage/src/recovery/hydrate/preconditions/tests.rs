use super::*;
use crate::EventSeq;
use SnapshotRecoveryInputViolation::{
    NoRecoveryData, SnapshotRunMismatch, TailRunMismatch, TailSeqNotAfterSnapshot,
};

#[test]
fn full_width_run_ids_preserve_the_offending_metadata() {
    let expected = RunId::new(u64::MAX);
    let actual = RunId::new(u64::from(u32::MAX));
    let seq = EventSeq::new(u64::MAX);
    assert_eq!(validate_snapshot_metadata(expected, seq, expected), Ok(()));
    assert_eq!(
        validate_snapshot_metadata(actual, seq, expected),
        Err(SnapshotRunMismatch {
            expected_run: expected,
            snapshot_run: actual,
            snapshot_seq: seq,
        })
    );
    assert_eq!(
        validate_tail_run_metadata(TailEventMetadata::new(actual, seq), expected),
        Err(TailRunMismatch { expected, actual })
    );
}

#[test]
fn strict_snapshot_cut_does_not_wrap_or_impose_contiguity() {
    for snapshot in [0, 1, u64::MAX - 1, u64::MAX] {
        for actual in [0, 1, u64::MAX - 1, u64::MAX] {
            let snapshot_seq = EventSeq::new(snapshot);
            let actual_seq = EventSeq::new(actual);
            let row = TailEventMetadata::new(RunId::new(0), actual_seq);
            let expected = match actual.cmp(&snapshot) {
                std::cmp::Ordering::Greater => Ok(()),
                _ => Err(TailSeqNotAfterSnapshot {
                    snapshot_seq,
                    actual_seq,
                }),
            };
            assert_eq!(
                validate_tail_seq_after_snapshot(row, snapshot_seq),
                expected
            );
        }
    }
}

#[test]
fn each_evidence_source_is_independently_sufficient() {
    let run = RunId::new(u64::MAX);
    for present in 0..8 {
        let expected = if present == 0 {
            Err(NoRecoveryData { run })
        } else {
            Ok(())
        };
        assert_eq!(
            validate_recovery_data_present(
                present & 1 == 0,
                present & 2 == 0,
                present & 4 == 0,
                run
            ),
            expected
        );
    }
}
