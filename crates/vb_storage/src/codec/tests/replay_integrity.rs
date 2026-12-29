use super::*;
use crate::{
    JournalEvent, constants::MAGIC_JOURNAL_EVENT, error::JournalError, records::RecordKind,
    types::EventSeq,
};
use vb_core::RunId;

use crate::codec::validation::{is_known_record_kind, validate_kind_family};

#[test]
fn journal_header_reports_first_wire_error() -> crate::test_assertions::TestResult {
    let header = encode_record_header(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        0x0102_0304_0506_0708,
        b"abc",
        3,
    )?;
    let decode = |bytes: &[u8], max| decode_record_header(bytes, MAGIC_JOURNAL_EVENT, max);
    for cut in 0..RECORD_HEADER_BYTES {
        check_condition!(matches!(
            decode(header.get(..cut).ok_or("invalid header cut")?, 0),
            Err(JournalError::UnexpectedEof)
        ));
    }
    let parsed = decode(&header, 3)?;
    check_assert_eq!(parsed.magic, MAGIC_JOURNAL_EVENT);
    check_assert_eq!(parsed.schema_version, CURRENT_SCHEMA_VERSION);
    check_assert_eq!(parsed.record_kind, RecordKind::RunAccepted.id());
    check_assert_eq!(parsed.header_len, RECORD_HEADER_LEN);
    check_assert_eq!(parsed.sequence, 0x0102_0304_0506_0708);
    check_assert_eq!(parsed.payload_len, 3);
    check_assert_eq!(parsed.payload_digest, *blake3::hash(b"abc").as_bytes());

    let mut damaged = header;
    damaged[CRC_OFFSET] ^= 1;
    check_condition!(matches!(
        decode(&damaged, 3),
        Err(JournalError::HeaderChecksumMismatch)
    ));
    check_condition!(matches!(
        decode(&damaged, 2),
        Err(JournalError::PayloadTooLarge { len: 3, max: 2 })
    ));
    damaged[..4].copy_from_slice(&0_u32.to_le_bytes());
    check_condition!(matches!(
        decode(&damaged, 2),
        Err(JournalError::BadMagic { found: 0 })
    ));
    Ok(())
}

#[test]
fn every_sequence_digest_and_checksum_bit_is_checked() -> crate::test_assertions::TestResult {
    for sequence in [0, u64::MAX] {
        let header = encode_record_header(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            sequence,
            b"crc",
            3,
        )?;
        let decoded = decode_record_header(&header, MAGIC_JOURNAL_EVENT, 3)?;
        check_assert_eq!(decoded.sequence, sequence);
        // Only mutate fields that cannot be rejected by earlier format gates.
        for offset in 16..RECORD_HEADER_BYTES {
            for bit in 0..8 {
                let mut damaged = header;
                *damaged.get_mut(offset).ok_or("missing header byte")? ^= 1 << bit;
                check_condition!(
                    matches!(
                        decode_record_header(&damaged, MAGIC_JOURNAL_EVENT, 3),
                        Err(JournalError::HeaderChecksumMismatch)
                    ),
                    "undetected corruption at byte {offset}, bit {bit}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn validate_replayed_event_match_returns_ok() {
    let run = RunId::new(10);
    let seq = EventSeq::new(5);
    let event = JournalEvent::RunKilled {
        run,
        seq,
        attempt: 1,
    };

    let result = validate_replayed_event(run, seq, &event);
    assert!(
        result.is_ok(),
        "matching run and seq for RunKilled must pass validation"
    );
}

#[test]
fn validate_replayed_event_seq_mismatch_returns_gap() {
    let run = RunId::new(10);
    let event = JournalEvent::RunKilled {
        run,
        seq: EventSeq::new(5),
        attempt: 1,
    };

    let result = validate_replayed_event(run, EventSeq::new(3), &event);
    assert!(
        matches!(
            result,
            Err(JournalError::SequenceGap { expected, actual })
            if expected == EventSeq::new(3) && actual == EventSeq::new(5)
        ),
        "seq mismatch must yield SequenceGap with correct expected/actual, got {:?}",
        result
    );
}

#[test]
fn validate_replayed_event_run_mismatch_returns_wrong_run() {
    let actual_run = RunId::new(10);
    let expected_run = RunId::new(20);
    let event = JournalEvent::RunKilled {
        run: actual_run,
        seq: EventSeq::new(0),
        attempt: 1,
    };

    let result = validate_replayed_event(expected_run, EventSeq::new(0), &event);
    assert!(
        matches!(
            result,
            Err(JournalError::WrongRun { expected, actual })
            if expected == expected_run && actual == actual_run
        ),
        "run mismatch must yield WrongRun with correct expected/actual, got {:?}",
        result
    );
}

#[test]
fn validate_replayed_event_preserves_runkilled_seq() {
    let run = RunId::new(42);
    let seq = EventSeq::new(99);
    let event = JournalEvent::RunKilled {
        run,
        seq,
        attempt: 1,
    };

    assert_eq!(event.seq(), seq);
    let result = validate_replayed_event(run, EventSeq::new(99), &event);
    assert!(
        result.is_ok(),
        "RunKilled with matching seq must pass replay"
    );
}

#[test]
fn validate_replayed_event_with_runkilled_at_boundary_seq_zero() {
    let run = RunId::new(1);
    let event = JournalEvent::RunKilled {
        run,
        seq: EventSeq::new(0),
        attempt: 1,
    };
    let result = validate_replayed_event(run, EventSeq::new(0), &event);
    assert!(result.is_ok(), "seq 0 must be valid for RunKilled replay");
}

#[test]
fn validate_replayed_event_with_runkilled_at_boundary_run_max() {
    let run = RunId::new(u64::MAX);
    let event = JournalEvent::RunKilled {
        run,
        seq: EventSeq::new(5),
        attempt: 1,
    };
    let result = validate_replayed_event(run, EventSeq::new(5), &event);
    assert!(
        result.is_ok(),
        "max RunId must be valid for RunKilled replay"
    );
}

#[test]
fn next_seq_max_returns_overflow() {
    let seq = EventSeq::new(u64::MAX);
    let result = next_seq(seq);
    assert!(
        matches!(result, Err(JournalError::SequenceOverflow)),
        "next_seq(u64::MAX) must return SequenceOverflow, got {:?}",
        result
    );
}

#[test]
fn next_seq_zero_returns_one() -> crate::test_assertions::TestResult {
    let seq = EventSeq::new(0);
    let result = next_seq(seq);
    check_condition!(result.is_ok(), "next_seq(0) must succeed");
    check_assert_eq!(result?, EventSeq::new(1));
    Ok(())
}

#[test]
fn next_seq_normal_increments() -> crate::test_assertions::TestResult {
    let seq = EventSeq::new(42);
    let result = next_seq(seq);
    check_condition!(result.is_ok(), "next_seq(42) must succeed");
    check_assert_eq!(result?, EventSeq::new(43));
    Ok(())
}

#[test]
fn next_seq_max_minus_one_returns_max() -> crate::test_assertions::TestResult {
    let seq = EventSeq::new(u64::MAX - 1);
    let result = next_seq(seq);
    check_condition!(result.is_ok(), "next_seq(u64::MAX-1) must succeed");
    check_assert_eq!(result?, EventSeq::new(u64::MAX));
    Ok(())
}

#[test]
fn kind_28_29_31_through_35_admission_for_journal_magic() {
    assert!(is_known_record_kind(28), "kind 28 must be known");
    assert!(
        validate_kind_family(MAGIC_JOURNAL_EVENT, 28).is_ok(),
        "kind 28 must be admitted for journal magic"
    );
    assert!(is_known_record_kind(29), "kind 29 must be known");
    assert!(
        validate_kind_family(MAGIC_JOURNAL_EVENT, 29).is_ok(),
        "kind 29 must be admitted for journal magic"
    );
    assert!(
        is_known_record_kind(31),
        "kind 31 (WaitResolved) must be known"
    );
    assert!(
        validate_kind_family(MAGIC_JOURNAL_EVENT, 31).is_ok(),
        "kind 31 (WaitResolved) must be admitted for journal magic"
    );
    assert!(
        is_known_record_kind(32),
        "kind 32 (ActionAbandoned) must be known"
    );
    assert!(
        validate_kind_family(MAGIC_JOURNAL_EVENT, 32).is_ok(),
        "kind 32 (ActionAbandoned) must be admitted for journal magic"
    );
    for kind in [33_u16, 34, 35, 36, 37] {
        assert!(is_known_record_kind(kind), "new unique kind must be known");
        assert!(
            validate_kind_family(MAGIC_JOURNAL_EVENT, kind).is_ok(),
            "new unique kind must be admitted for journal magic"
        );
    }
    assert!(
        is_known_record_kind(38),
        "kind 38 (PolicyDecision) must be known"
    );
    assert!(
        validate_kind_family(MAGIC_JOURNAL_EVENT, 38).is_ok(),
        "kind 38 must be admitted for journal magic"
    );
    assert!(!is_known_record_kind(255), "kind 255 must remain unknown");
    assert!(
        matches!(
            validate_kind_family(MAGIC_JOURNAL_EVENT, 255),
            Err(JournalError::UnknownRecordKind { .. })
        ),
        "kind 255 must be rejected for journal magic"
    );
}

#[test]
fn runkilled_with_valid_fields_is_valid() {
    let event = JournalEvent::RunKilled {
        run: RunId::new(42),
        seq: EventSeq::new(0),
        attempt: 1,
    };
    assert!(event.is_valid());
}

#[test]
fn runkilled_with_zero_run_is_invalid() {
    let event = JournalEvent::RunKilled {
        run: RunId::new(0),
        seq: EventSeq::new(0),
        attempt: 1,
    };
    assert!(!event.is_valid(), "RunKilled with RunId(0) must be invalid");
}

#[test]
fn runkilled_with_zero_attempt_is_invalid() {
    let event = JournalEvent::RunKilled {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        attempt: 0,
    };
    assert!(
        !event.is_valid(),
        "RunKilled with attempt=0 must be invalid"
    );
}

#[test]
fn runkilled_with_overflow_seq_is_invalid() {
    let event = JournalEvent::RunKilled {
        run: RunId::new(1),
        seq: EventSeq::new(u64::MAX),
        attempt: 1,
    };
    assert!(!event.is_valid(), "RunKilled with seq=MAX must be invalid");
}

#[test]
fn runkilled_record_kind_returns_run_killed() {
    let event = JournalEvent::RunKilled {
        run: RunId::new(5),
        seq: EventSeq::new(3),
        attempt: 2,
    };
    assert_eq!(event.record_kind(), RecordKind::RunKilled);
}

#[test]
fn runkilled_run_id_returns_correct_value() {
    let event = JournalEvent::RunKilled {
        run: RunId::new(77),
        seq: EventSeq::new(1),
        attempt: 1,
    };
    assert_eq!(event.run_id(), RunId::new(77));
}

#[test]
fn runkilled_attempt_returns_some_attempt() {
    let event = JournalEvent::RunKilled {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        attempt: 7,
    };
    assert_eq!(event.attempt(), Some(7));
}

#[test]
fn runkilled_distinct_from_runcancelled_in_replay_validation() {
    let run = RunId::new(50);
    let seq = EventSeq::new(2);

    let killed = JournalEvent::RunKilled {
        run,
        seq,
        attempt: 1,
    };
    let cancelled = JournalEvent::RunCancelled {
        run,
        seq,
        attempt: 1,
        reason: None,
    };

    assert_ne!(
        killed.record_kind(),
        cancelled.record_kind(),
        "RunKilled and RunCancelled must have distinct RecordKind values"
    );

    assert!(validate_replayed_event(run, seq, &killed).is_ok());
    assert!(validate_replayed_event(run, seq, &cancelled).is_ok());
}
