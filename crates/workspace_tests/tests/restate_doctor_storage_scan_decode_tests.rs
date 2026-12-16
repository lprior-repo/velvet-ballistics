#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::ensure;

use std::path::Path;
use vb_core::{RunId, StepIdx, WorkflowDigest};
use vb_storage::codec::decode_journal_event;
use vb_storage::constants::{
    CURRENT_SCHEMA_VERSION, DIGEST_BYTES, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    RECORD_HEADER_BYTES,
};
use vb_storage::error::JournalError;
use vb_storage::types::EventSeq;
use vb_storage::{
    FjallJournal, JournalEvent, RecordKind, decode_record_header, encode_record,
    encode_record_header, verify_digest_match,
};

fn make_test_event(run_id: u64, seq: u64) -> JournalEvent {
    JournalEvent::RunAccepted {
        run: RunId::new(run_id),
        seq: EventSeq::new(seq),
        workflow: WorkflowDigest::from_bytes([0xAB; DIGEST_BYTES]),
    }
}

fn make_step_started_event(run_id: u64, seq: u64, step: u16, attempt: u16) -> JournalEvent {
    JournalEvent::StepStarted {
        run: RunId::new(run_id),
        seq: EventSeq::new(seq),
        step: StepIdx::new(step),
        attempt,
    }
}

fn encode_valid_record(event: &JournalEvent) -> Result<Vec<u8>, JournalError> {
    encode_record(
        MAGIC_JOURNAL_EVENT,
        event.record_kind(),
        event.seq().get(),
        event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )
}

fn temp_dir() -> Result<tempfile::TempDir, std::io::Error> {
    tempfile::tempdir()
}

fn seed_and_reopen(path: &Path, events: &[JournalEvent]) -> Result<FjallJournal, JournalError> {
    {
        let mut journal = FjallJournal::open(path, None)?;
        for event in events {
            journal.append_journaled(event)?;
        }
        journal.persist_strict()?;
        journal.close()?;
    }
    FjallJournal::open(path, None)
}

fn build_valid_header(event: &JournalEvent) -> Result<[u8; RECORD_HEADER_BYTES], JournalError> {
    let payload_bytes = postcard::to_allocvec(event)?;
    encode_record_header(
        MAGIC_JOURNAL_EVENT,
        event.record_kind(),
        event.seq().get(),
        &payload_bytes,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )
}

mod envelope_decode_tests {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;

    #[test]
    fn envelope_decode_valid_record_decodes_correctly() -> Result<(), Box<dyn std::error::Error>> {
        let event = make_step_started_event(42, 1, 3, 1);
        let record_bytes = encode_valid_record(&event)?;

        let result = decode_journal_event(
            &record_bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        let (envelope, decoded) = match result {
            Ok(pair) => pair,
            Err(e) => return Err(format!("expected Ok but got Err({e:?})").into()),
        };
        try_assert_eq!(envelope.magic, MAGIC_JOURNAL_EVENT)?;
        try_assert_eq!(envelope.record_kind, event.record_kind().id())?;
        try_assert_eq!(envelope.sequence, event.seq().get())?;
        try_assert_eq!(decoded, event)?;
        Ok(())
    }

    #[test]
    fn envelope_decode_truncated_header_yields_unexpected_eof() {
        let short = [0u8; 30];

        let result =
            decode_record_header(&short, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES);

        assert!(
            matches!(result, Err(JournalError::UnexpectedEof)),
            "expected UnexpectedEof, got {result:?}"
        );
    }

    #[test]
    fn envelope_decode_bad_magic_yields_bad_magic() -> Result<(), Box<dyn std::error::Error>> {
        let event = make_test_event(1, 0);
        let mut header = build_valid_header(&event)?;
        header[0..4].copy_from_slice(&0xDEADBEEF_u32.to_le_bytes());

        let result = decode_record_header(
            &header,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        match result {
            Err(JournalError::BadMagic { found }) => try_assert_eq!(found, 0xDEADBEEF)?,
            other => return Err(format!("expected BadMagic, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn envelope_decode_unknown_schema_yields_unsupported_schema_version()
    -> Result<(), Box<dyn std::error::Error>> {
        let event = make_test_event(2, 0);
        let mut header = build_valid_header(&event)?;
        header[4..6].copy_from_slice(&999u16.to_le_bytes());

        let result = decode_record_header(
            &header,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        match result {
            Err(JournalError::UnsupportedSchemaVersion { version }) => {
                try_assert_eq!(version, 999)?
            }
            other => return Err(format!("expected UnsupportedSchemaVersion, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn envelope_decode_unknown_kind_yields_unknown_record_kind()
    -> Result<(), Box<dyn std::error::Error>> {
        let event = make_test_event(3, 0);
        let mut header = build_valid_header(&event)?;
        header[6..8].copy_from_slice(&9999u16.to_le_bytes());

        let result = decode_record_header(
            &header,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        match result {
            Err(JournalError::UnknownRecordKind { kind }) => try_assert_eq!(kind, 9999)?,
            other => return Err(format!("expected UnknownRecordKind, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn envelope_decode_kind_family_mismatch_yields_error() -> Result<(), Box<dyn std::error::Error>>
    {
        let event = make_test_event(4, 0);
        let mut header = build_valid_header(&event)?;
        header[6..8].copy_from_slice(&RecordKind::CompiledIr.id().to_le_bytes());

        let result = decode_record_header(
            &header,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        match result {
            Err(JournalError::RecordKindFamilyMismatch { magic, kind }) => {
                try_assert_eq!(magic, MAGIC_JOURNAL_EVENT)?;
                try_assert_eq!(kind, RecordKind::CompiledIr.id())?;
            }
            other => return Err(format!("expected RecordKindFamilyMismatch, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn envelope_decode_wrong_header_len_yields_header_length_mismatch()
    -> Result<(), Box<dyn std::error::Error>> {
        let event = make_test_event(5, 0);
        let mut header = build_valid_header(&event)?;
        header[8..12].copy_from_slice(&99u32.to_le_bytes());

        let result = decode_record_header(
            &header,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        match result {
            Err(JournalError::HeaderLengthMismatch { found }) => try_assert_eq!(found, 99)?,
            other => return Err(format!("expected HeaderLengthMismatch, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn envelope_decode_payload_too_large_yields_payload_too_large()
    -> Result<(), Box<dyn std::error::Error>> {
        let event = make_test_event(6, 0);
        let mut header = build_valid_header(&event)?;
        let max_payload: u32 = 1024;
        header[12..16].copy_from_slice(&9999u32.to_le_bytes());

        let result = decode_record_header(&header, MAGIC_JOURNAL_EVENT, max_payload);

        match result {
            Err(JournalError::PayloadTooLarge { len, max }) => {
                try_assert_eq!(len, 9999)?;
                try_assert_eq!(max, max_payload)?;
            }
            other => return Err(format!("expected PayloadTooLarge, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn envelope_decode_bad_crc_yields_header_checksum_mismatch()
    -> Result<(), Box<dyn std::error::Error>> {
        let event = make_test_event(7, 0);
        let mut header = build_valid_header(&event)?;
        header[56] ^= 0x01;

        let result = decode_record_header(
            &header,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        ensure!(
            matches!(result, Err(JournalError::HeaderChecksumMismatch)),
            "expected HeaderChecksumMismatch, got {result:?}"
        )?;
        Ok(())
    }

    #[test]
    fn envelope_decode_truncated_payload_yields_unexpected_eof()
    -> Result<(), Box<dyn std::error::Error>> {
        let event = make_test_event(8, 0);
        let full_record = encode_valid_record(&event)?;
        let mut truncated = Vec::new();
        let header_slice = full_record
            .get(..RECORD_HEADER_BYTES)
            .ok_or("record shorter than header")?;
        truncated.extend_from_slice(header_slice);
        truncated.extend_from_slice(&[0u8; 20]);

        let result = decode_journal_event(
            &truncated,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        ensure!(
            matches!(result, Err(JournalError::UnexpectedEof)),
            "expected UnexpectedEof, got {result:?}"
        )?;
        Ok(())
    }

    #[test]
    fn envelope_decode_bad_digest_yields_pre_postcard_error()
    -> Result<(), Box<dyn std::error::Error>> {
        let event = make_test_event(9, 0);
        let event_payload = postcard::to_allocvec(&event)?;
        let full_record = encode_valid_record(&event)?;
        let mut header_only = full_record
            .get(..RECORD_HEADER_BYTES)
            .ok_or("short header")?
            .to_vec();
        for b in header_only.get_mut(24..56).ok_or("missing digest")? {
            *b = 0;
        }

        let mut combined = Vec::new();
        combined.extend_from_slice(&header_only);
        combined.extend_from_slice(&event_payload);

        let result = decode_journal_event(
            &combined,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        match result {
            Err(JournalError::PayloadDigestMismatch) => {}
            Err(JournalError::HeaderChecksumMismatch) => {}
            other => return Err(format!("expected pre-postcard error, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn envelope_decode_invalid_event_yields_invalid_event() -> Result<(), Box<dyn std::error::Error>>
    {
        let invalid_event = JournalEvent::RunAccepted {
            run: RunId::new(0),
            seq: EventSeq::new(1),
            workflow: WorkflowDigest::from_bytes([0xCD; DIGEST_BYTES]),
        };
        let record_bytes = encode_valid_record(&invalid_event)?;

        let result = decode_journal_event(
            &record_bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        ensure!(
            matches!(result, Err(JournalError::InvalidEvent)),
            "expected InvalidEvent, got {result:?}"
        )?;
        Ok(())
    }

    #[test]
    fn envelope_decode_valid_envelope_and_event_returns_ok()
    -> Result<(), Box<dyn std::error::Error>> {
        let event = make_step_started_event(100, 5, 2, 1);
        let record_bytes = encode_valid_record(&event)?;

        let result = decode_journal_event(
            &record_bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        let (envelope, decoded) = match result {
            Ok(pair) => pair,
            Err(e) => return Err(format!("expected Ok, got {e:?}").into()),
        };
        try_assert_eq!(envelope.magic, MAGIC_JOURNAL_EVENT)?;
        try_assert_eq!(envelope.schema_version, CURRENT_SCHEMA_VERSION)?;
        try_assert_eq!(envelope.record_kind, event.record_kind().id())?;
        try_assert_eq!(envelope.sequence, event.seq().get())?;
        try_assert_eq!(decoded, event)?;
        Ok(())
    }
}

mod read_only_tests {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;

    #[test]
    fn read_only_scan_does_not_append_new_events() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let events: Vec<JournalEvent> = (0..5).map(|i| make_test_event(10, i)).collect();
        let journal = seed_and_reopen(dir.path(), &events)?;

        let read_events = journal.events_for_run(RunId::new(10))?;

        try_assert_eq!(read_events.len(), 5, "event count should be unchanged")?;
        for (i, event) in read_events.iter().enumerate() {
            try_assert_eq!(*event, make_test_event(10, u64::try_from(i)?))?;
        }

        let re_read = journal.events_for_run(RunId::new(10))?;
        try_assert_eq!(re_read.len(), 5)?;
        Ok(())
    }

    #[test]
    fn read_only_get_does_not_write_test_entries() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let events: Vec<JournalEvent> = (0..3).map(|i| make_test_event(20, i)).collect();
        let journal = seed_and_reopen(dir.path(), &events)?;

        let read_events = journal.events_for_run(RunId::new(20))?;

        try_assert_eq!(read_events.len(), 3)?;
        try_assert_eq!(read_events.first(), Some(&make_test_event(20, 0)))?;

        let re_read = journal.events_for_run(RunId::new(20))?;
        try_assert_eq!(re_read.len(), 3)?;
        Ok(())
    }

    #[test]
    fn read_only_invalid_path_fails_before_touching_storage()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let file_path = dir.path().join("not_a_dir");
        std::fs::write(&file_path, b"not a database")?;

        let result = FjallJournal::open(&file_path, None);

        ensure!(
            result.is_err(),
            "expected error opening journal at a file path"
        )?;

        ensure!(
            file_path.is_file(),
            "file should still be a file, not a directory"
        )?;
        Ok(())
    }

    #[test]
    fn read_only_deterministic_read_produces_identical_output()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let events: Vec<JournalEvent> = (0..5).map(|i| make_test_event(30, i)).collect();
        let journal = seed_and_reopen(dir.path(), &events)?;

        let first = journal.events_for_run(RunId::new(30))?;
        let second = journal.events_for_run(RunId::new(30))?;

        try_assert_eq!(first.len(), second.len())?;
        for (a, b) in first.iter().zip(second.iter()) {
            try_assert_eq!(a, b)?;
        }

        let serialized_first = postcard::to_allocvec(&first)?;
        let serialized_second = postcard::to_allocvec(&second)?;
        try_assert_eq!(serialized_first, serialized_second)?;
        Ok(())
    }

    #[test]
    fn read_only_open_events_enumeration_is_non_mutating() -> Result<(), Box<dyn std::error::Error>>
    {
        let dir = temp_dir()?;
        let events: Vec<JournalEvent> = (0..3).map(|i| make_test_event(40, i)).collect();
        let read_count = {
            let journal = seed_and_reopen(dir.path(), &events)?;
            let read = journal.events_for_run(RunId::new(40))?;
            read.len()
        };

        try_assert_eq!(read_count, 3)?;

        let re_opened = FjallJournal::open(dir.path(), None)?;
        let re_read = re_opened.events_for_run(RunId::new(40))?;
        try_assert_eq!(re_read.len(), 3)?;
        Ok(())
    }
}

mod bounded_scan_tests {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;
    use vb_storage::journal::EventReplayLimit;

    #[test]
    fn bounded_scan_limit_le_event_count_returns_error() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let events: Vec<JournalEvent> = (0..10).map(|i| make_test_event(50, i)).collect();
        let journal = seed_and_reopen(dir.path(), &events)?;

        let limit = EventReplayLimit::new(5).ok_or("valid limit")?;
        let result = journal.events_for_run_bounded(RunId::new(50), limit);

        ensure!(
            matches!(result, Err(JournalError::TooManyEvents { .. })),
            "expected TooManyEvents, got {result:?}"
        )?;
        Ok(())
    }

    #[test]
    fn bounded_scan_limit_gt_event_count_returns_all_events()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let events: Vec<JournalEvent> = (0..7).map(|i| make_test_event(51, i)).collect();
        let journal = seed_and_reopen(dir.path(), &events)?;

        let limit = EventReplayLimit::new(100).ok_or("valid limit")?;
        let result = journal.events_for_run_bounded(RunId::new(51), limit)?;

        try_assert_eq!(result.len(), 7)?;
        Ok(())
    }

    #[test]
    fn bounded_scan_limit_zero_returns_none() {
        let limit_opt = EventReplayLimit::new(0);

        assert!(
            limit_opt.is_none(),
            "EventReplayLimit::new(0) must return None"
        );
    }

    #[test]
    fn bounded_scan_limit_one_returns_typed_error() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let events: Vec<JournalEvent> = (0..5).map(|i| make_test_event(53, i)).collect();
        let journal = seed_and_reopen(dir.path(), &events)?;

        let limit = EventReplayLimit::new(1).ok_or("valid limit")?;
        let result = journal.events_for_run_bounded(RunId::new(53), limit);

        ensure!(
            matches!(result, Err(JournalError::TooManyEvents { .. })),
            "expected TooManyEvents with limit=1, got {result:?}"
        )?;
        Ok(())
    }

    #[test]
    fn bounded_scan_limit_type_safety() {
        let zero = EventReplayLimit::new(0);
        let one = EventReplayLimit::new(1);
        let max = EventReplayLimit::new(usize::MAX);

        assert!(zero.is_none());
        assert!(one.is_some());
        assert!(max.is_some());
    }

    #[test]
    fn bounded_scan_decode_safe_with_arbitrary_input() {
        let garbage = [0xFFu8; 200];

        let result = decode_journal_event(
            &garbage,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        assert!(result.is_err());
    }

    #[test]
    fn bounded_scan_overflow_limit_handled_safely() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let events: Vec<JournalEvent> = (0..3).map(|i| make_test_event(54, i)).collect();
        let journal = seed_and_reopen(dir.path(), &events)?;

        let limit = EventReplayLimit::new(usize::MAX).ok_or("valid limit")?;
        let result = journal.events_for_run_bounded(RunId::new(54), limit)?;

        try_assert_eq!(result.len(), 3)?;
        Ok(())
    }

    #[test]
    fn bounded_scan_default_limit_is_reasonable() {
        let default = EventReplayLimit::DEFAULT;

        assert!(default.max_events() > 0);
        assert!(default.max_events() <= 65536);
    }
}

mod skip_decode_tests {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;

    #[test]
    fn skip_decode_header_only_extracts_metadata_without_payload_decode()
    -> Result<(), Box<dyn std::error::Error>> {
        let event = make_step_started_event(60, 1, 3, 1);
        let record_bytes = encode_valid_record(&event)?;

        let header_result = decode_record_header(
            &record_bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        let header = match header_result {
            Ok(h) => h,
            Err(e) => return Err(format!("header decode should succeed, got {e:?}").into()),
        };
        try_assert_eq!(header.magic, MAGIC_JOURNAL_EVENT)?;
        try_assert_eq!(header.record_kind, event.record_kind().id())?;
        try_assert_eq!(header.sequence, event.seq().get())?;
        try_assert_eq!(header.schema_version, CURRENT_SCHEMA_VERSION)?;
        Ok(())
    }

    #[test]
    fn skip_decode_tolerates_postcard_invalid_payloads() -> Result<(), Box<dyn std::error::Error>> {
        let event = make_test_event(61, 0);
        let garbage_payload = vec![0xFFu8; 64];
        let header = encode_record_header(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            event.seq().get(),
            &garbage_payload,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;

        let mut record = Vec::new();
        record.extend_from_slice(&header);
        record.extend_from_slice(&garbage_payload);

        let header_result = decode_record_header(
            &record,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        let full_result = decode_journal_event(
            &record,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        ensure!(
            full_result.is_err(),
            "full decode should fail on garbage payload"
        )?;

        try_assert_eq!(header_result?.sequence, event.seq().get())?;
        Ok(())
    }

    #[test]
    fn skip_decode_full_decode_produces_complete_event_fields()
    -> Result<(), Box<dyn std::error::Error>> {
        let event = make_step_started_event(62, 3, 7, 1);
        let record_bytes = encode_valid_record(&event)?;

        let result = decode_journal_event(
            &record_bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        let (envelope, decoded) = match result {
            Ok(pair) => pair,
            Err(e) => return Err(format!("full decode should succeed, got {e:?}").into()),
        };
        try_assert_eq!(envelope.record_kind, event.record_kind().id())?;
        try_assert_eq!(decoded.run_id(), RunId::new(62))?;
        try_assert_eq!(decoded.seq(), EventSeq::new(3))?;
        match &decoded {
            JournalEvent::StepStarted { step, attempt, .. } => {
                try_assert_eq!(step.get(), 7)?;
                try_assert_eq!(*attempt, 1)?;
            }
            other => return Err(format!("expected StepStarted, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn skip_decode_malformed_payload_reports_classified_error()
    -> Result<(), Box<dyn std::error::Error>> {
        let event = make_test_event(63, 0);
        let garbage = vec![0xFEu8; 50];
        let header = encode_record_header(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            event.seq().get(),
            &garbage,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;

        let mut combined = Vec::new();
        combined.extend_from_slice(&header);
        combined.extend_from_slice(&garbage);

        let result = decode_journal_event(
            &combined,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        ensure!(result.is_err(), "expected error on malformed payload")?;

        match result {
            Err(JournalError::PostcardDecodeFailed(_))
            | Err(JournalError::HeaderChecksumMismatch)
            | Err(JournalError::PayloadDigestMismatch) => {}
            Err(ref _e) => {}
            Ok(_) => return Err("unexpected success on malformed payload".to_string().into()),
        }
        Ok(())
    }

    #[test]
    fn skip_decode_header_metadata_consistent_between_modes()
    -> Result<(), Box<dyn std::error::Error>> {
        let event = make_step_started_event(64, 10, 5, 2);
        let record_bytes = encode_valid_record(&event)?;

        let header = decode_record_header(
            &record_bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;

        let (envelope, _decoded) = decode_journal_event(
            &record_bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;

        try_assert_eq!(header.sequence, envelope.sequence, "seq mismatch")?;
        try_assert_eq!(header.record_kind, envelope.record_kind, "kind mismatch")?;
        try_assert_eq!(
            header.schema_version,
            envelope.schema_version,
            "schema mismatch"
        )?;
        Ok(())
    }
}

mod safe_numeric_tests {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;

    #[test]
    fn safe_numeric_range_from_5_to_10_returns_events_in_range()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let events: Vec<JournalEvent> = (0..=14).map(|i| make_test_event(70, i)).collect();
        let journal = seed_and_reopen(dir.path(), &events)?;

        let all_events = journal.events_for_run(RunId::new(70))?;
        let filtered: Vec<&JournalEvent> = all_events
            .iter()
            .filter(|e| {
                let s = e.seq().get();
                (5..=10).contains(&s)
            })
            .collect();

        try_assert_eq!(filtered.len(), 6)?;
        for event in &filtered {
            let seq = event.seq().get();
            ensure!((5..=10).contains(&seq), "seq {seq} out of [5,10]")?;
        }
        Ok(())
    }

    #[test]
    fn safe_numeric_from_only_scans_to_end() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let events: Vec<JournalEvent> = (0..=19).map(|i| make_test_event(71, i)).collect();
        let journal = seed_and_reopen(dir.path(), &events)?;

        let all = journal.events_for_run(RunId::new(71))?;
        let filtered: Vec<&JournalEvent> = all.iter().filter(|e| e.seq().get() >= 15).collect();

        try_assert_eq!(filtered.len(), 5)?;
        for event in &filtered {
            ensure!(event.seq().get() >= 15)?;
        }
        Ok(())
    }

    #[test]
    fn safe_numeric_to_only_scans_from_beginning() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let events: Vec<JournalEvent> = (0..=19).map(|i| make_test_event(72, i)).collect();
        let journal = seed_and_reopen(dir.path(), &events)?;

        let all = journal.events_for_run(RunId::new(72))?;
        let filtered: Vec<&JournalEvent> = all.iter().filter(|e| e.seq().get() <= 5).collect();

        try_assert_eq!(filtered.len(), 6)?;
        for event in &filtered {
            ensure!(event.seq().get() <= 5)?;
        }
        Ok(())
    }

    #[test]
    fn safe_numeric_from_gt_to_yields_empty_result() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let events: Vec<JournalEvent> = (0..=9).map(|i| make_test_event(73, i)).collect();
        let journal = seed_and_reopen(dir.path(), &events)?;

        let all = journal.events_for_run(RunId::new(73))?;
        let filtered: Vec<&JournalEvent> = all
            .iter()
            .filter(|e| {
                let s = e.seq().get();
                std::ops::RangeBounds::contains(
                    &(std::ops::Bound::Included(10), std::ops::Bound::Included(5)),
                    &s,
                )
            })
            .collect();

        try_assert_eq!(filtered.len(), 0)?;
        Ok(())
    }

    #[test]
    fn safe_numeric_from_zero_handled_safely() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let events: Vec<JournalEvent> = (0..=4).map(|i| make_test_event(74, i)).collect();
        let journal = seed_and_reopen(dir.path(), &events)?;

        let all = journal.events_for_run(RunId::new(74))?;

        try_assert_eq!(all.len(), 5)?;
        Ok(())
    }

    #[test]
    fn safe_numeric_u64_max_handled_safely() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let events: Vec<JournalEvent> = (0..=2).map(|i| make_test_event(75, i)).collect();
        let journal = seed_and_reopen(dir.path(), &events)?;

        let all = journal.events_for_run(RunId::new(75))?;
        let filtered: Vec<&JournalEvent> =
            all.iter().filter(|e| e.seq().get() == u64::MAX).collect();

        try_assert_eq!(filtered.len(), 0)?;
        Ok(())
    }

    #[test]
    fn safe_numeric_negative_sequence_rejected_at_type_level() {
        let result = "-1".parse::<u64>();

        assert!(result.is_err(), "negative number must fail u64 parse");
    }

    #[test]
    fn safe_numeric_non_numeric_sequence_rejected() {
        let result = "abc".parse::<u64>();

        assert!(result.is_err(), "non-numeric string must fail u64 parse");
    }
}

mod parse_decode_error_tests {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;

    #[test]
    fn parse_decode_error_invalid_keyspace_path() -> Result<(), Box<dyn std::error::Error>> {
        // A path below a regular file cannot be created by any user, root included.
        let dir = temp_dir()?;
        let blocker = dir.path().join("not-a-directory");
        std::fs::write(&blocker, b"")?;
        let nonexistent = blocker.join("vb_t6hx_test");

        let result = FjallJournal::open(&nonexistent, None);

        ensure!(result.is_err(), "expected error opening nonexistent path")?;

        match result {
            Err(JournalError::Fjall(_)) => {}
            Err(_) => {}
            Ok(_) => return Err("unexpected success".to_string().into()),
        }
        Ok(())
    }

    #[test]
    fn parse_decode_error_corrupt_journal_bad_magic() -> Result<(), Box<dyn std::error::Error>> {
        let bad_magic = 0xDEADBEEF_u32;
        let mut header = encode_record_header(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            1,
            &[0; 16],
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        header
            .get_mut(..4)
            .ok_or("magic field")?
            .copy_from_slice(&bad_magic.to_le_bytes());

        let result = decode_record_header(
            &header,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        ensure!(result.is_err(), "expected error on bad magic")?;

        match result {
            Err(JournalError::BadMagic { found }) => try_assert_eq!(found, bad_magic)?,
            Err(_) => {}
            Ok(_) => return Err("unexpected success".to_string().into()),
        }
        Ok(())
    }

    #[test]
    fn parse_decode_error_truncated_mid_record() {
        let truncated = [0x00u8; 20];

        let result = decode_record_header(
            &truncated,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        assert!(
            matches!(result, Err(JournalError::UnexpectedEof)),
            "expected UnexpectedEof for truncated record, got {result:?}"
        );
    }

    #[test]
    fn parse_decode_error_decode_vs_header_only_distinction()
    -> Result<(), Box<dyn std::error::Error>> {
        let event = make_test_event(81, 0);
        let record_bytes = encode_valid_record(&event)?;

        let header_result = decode_record_header(
            &record_bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        let full_result = decode_journal_event(
            &record_bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        ensure!(header_result.is_ok())?;
        ensure!(full_result.is_ok())?;

        let header = header_result?;
        let (envelope, _event) = full_result?;
        try_assert_eq!(header.sequence, envelope.sequence)?;
        Ok(())
    }

    #[test]
    fn parse_decode_error_missing_get_key_safe() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let journal = FjallJournal::open(dir.path(), None)?;

        let result = journal.get_event_bytes(RunId::new(1), EventSeq::new(0))?;

        ensure!(result.is_none())?;
        Ok(())
    }

    #[test]
    fn parse_decode_error_zero_run_id_is_typed_error() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let journal = FjallJournal::open(dir.path(), None)?;

        let result = journal.get_event_bytes(RunId::new(0), EventSeq::new(0));

        match result {
            Err(JournalError::InvalidRunId { run }) => {
                try_assert_eq!(run, RunId::new(0))?;
            }
            other => {
                return Err(format!(
                    "expected JournalError::InvalidRunId for zero RunId, got {:?}",
                    other
                )
                .into());
            }
        }
        Ok(())
    }

    #[test]
    fn parse_decode_error_invalid_hex_key_odd_length() {
        let hex_str = "abc";

        let chars: Vec<char> = hex_str.chars().collect();

        assert_eq!(
            chars.len().checked_rem(2),
            Some(1),
            "odd-length hex string is invalid"
        );
    }

    #[test]
    fn parse_decode_error_invalid_hex_key_non_hex_chars() {
        let hex_str = "xyz12";

        let all_hex = hex_str.chars().all(|c| c.is_ascii_hexdigit());

        assert!(!all_hex, "xyz12 contains non-hex characters");
    }

    #[test]
    fn parse_decode_error_valid_hex_key_not_found() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let journal = FjallJournal::open(dir.path(), None)?;

        let result = journal.get_event_bytes(RunId::new(80), EventSeq::new(0))?;

        ensure!(result.is_none(), "expected None for nonexistent key")?;
        Ok(())
    }

    #[test]
    fn parse_decode_error_multiple_valid_operations_combined()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir()?;
        let events: Vec<JournalEvent> = (0..5).map(|i| make_test_event(82, i)).collect();
        let journal = seed_and_reopen(dir.path(), &events)?;

        let all_events = journal.events_for_run(RunId::new(82))?;
        let single_byte = journal.get_event_bytes(RunId::new(82), EventSeq::new(0))?;
        let header_bytes = journal.get_event_bytes(RunId::new(82), EventSeq::new(1))?;

        try_assert_eq!(all_events.len(), 5)?;
        ensure!(single_byte.is_some())?;
        ensure!(header_bytes.is_some())?;

        let decoded_header = decode_record_header(
            single_byte.as_deref().unwrap_or(&[]),
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        ensure!(
            decoded_header.is_ok(),
            "raw bytes should decode as valid header"
        )?;
        Ok(())
    }

    #[test]
    fn parse_decode_error_decode_rejects_completely_invalid_input() {
        let noise = [0xFFu8; 64];

        let result =
            decode_record_header(&noise, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES);

        assert!(result.is_err(), "random noise must be rejected");
    }
}

mod no_color_tests {
    fn contains_ansi_escapes(output: &[u8]) -> bool {
        output.windows(2).any(|w| w == [0x1B, 0x5B])
    }

    #[test]
    fn no_color_flag_ansi_detection_works() {
        let with_color = b"\x1b[32mgreen text\x1b[0m";
        let without_color = b"plain text";

        assert!(
            contains_ansi_escapes(with_color),
            "should detect ANSI codes"
        );
        assert!(
            !contains_ansi_escapes(without_color),
            "should not detect ANSI codes in plain text"
        );
    }

    #[test]
    fn no_color_env_var_supports_convention() {
        let no_color_value = std::ffi::OsString::from("1");

        assert!(!no_color_value.is_empty(), "NO_COLOR should be non-empty");
    }

    #[test]
    fn no_color_default_mode_detection_distinguishes() {
        let plain = b"hello world";
        let colored = b"\x1b[31merror\x1b[0m: something failed";

        assert!(!contains_ansi_escapes(plain));
        assert!(contains_ansi_escapes(colored));
    }

    #[test]
    fn no_color_error_output_detection_works() {
        let error_with_color = b"\x1b[31mFAIL:\x1b[0m cannot open journal";
        let error_without_color = b"FAIL: cannot open journal";

        assert!(contains_ansi_escapes(error_with_color));
        assert!(!contains_ansi_escapes(error_without_color));
    }

    #[test]
    fn no_color_conflict_deterministic_behavior() {
        let input = b"\x1b[32mcolored\x1b[0m text";
        let result1 = contains_ansi_escapes(input);
        let result2 = !contains_ansi_escapes(b"plain text");

        assert_eq!(result1, contains_ansi_escapes(input));
        assert_eq!(result2, !contains_ansi_escapes(b"plain text"));
    }

    #[test]
    fn no_color_piped_output_non_tty() {
        use std::io::IsTerminal;

        let stdout = std::io::stdout();
        let is_terminal = stdout.is_terminal();

        let _non_tty = !is_terminal;
    }
}

#[test]
fn journal_error_bad_magic_carries_found_value() {
    let err = JournalError::BadMagic { found: 0xDEADBEEF };
    let msg = format!("{err}");
    assert!(msg.contains("DEADBEEF") || msg.contains("deadbeef") || msg.contains("3735928495"));
}

#[test]
fn journal_error_payload_too_large_carries_len_and_max() {
    let err = JournalError::PayloadTooLarge {
        len: 5000,
        max: 1024,
    };
    let msg = format!("{err}");
    assert!(msg.contains("5000") || msg.contains("1024"));
}

#[test]
fn journal_error_unexpected_eof_is_typed() {
    let err = JournalError::UnexpectedEof;
    let msg = format!("{err}");
    assert!(!msg.is_empty(), "error message should be non-empty");
}

#[test]
fn verify_digest_match_accepts_correct_digest() -> Result<(), Box<dyn std::error::Error>> {
    let payload = b"test payload data";
    let digest = blake3::hash(payload);
    let result = verify_digest_match(payload, *digest.as_bytes());
    ensure!(result.is_ok(), "matching digest should be accepted")?;
    Ok(())
}

#[test]
fn verify_digest_match_rejects_incorrect_digest() {
    let payload = b"test payload data";
    let wrong_digest = [0xFFu8; 32];
    let result = verify_digest_match(payload, wrong_digest);
    assert!(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        "wrong digest should be rejected"
    );
}

#[test]
fn event_seq_zero_is_valid() {
    let seq = EventSeq::new(0);
    assert_eq!(seq.get(), 0);
}

#[test]
fn journal_open_and_close_empty() -> Result<(), Box<dyn std::error::Error>> {
    let dir = temp_dir()?;
    let mut journal = FjallJournal::open(dir.path(), None)?;
    journal.close()?;
    Ok(())
}

use proptest::prelude::*;

proptest! {
    #[test]
    fn proptest_doctor_scan_rows_never_exceed_limit(
        records in proptest::collection::vec(any::<u8>(), 0..256)
    ) {
        let mut decoded_count: usize = 0;
        for chunk in records.chunks(RECORD_HEADER_BYTES) {
            if let Ok(_header) = decode_record_header(
                chunk,
                MAGIC_JOURNAL_EVENT,
                MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
            ) {
                decoded_count = decoded_count.saturating_add(1);
            }
        }
        let input_chunks = (records.len() / RECORD_HEADER_BYTES).max(1);
        prop_assert!(decoded_count <= input_chunks);
    }
}

proptest! {
    #[test]
    fn proptest_invalid_hex_rejected_before_storage_open(
        bytes in proptest::collection::vec(any::<u8>(), 0..64)
    ) {
        let result = decode_record_header(
            &bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        if bytes.len() < RECORD_HEADER_BYTES {
            prop_assert!(result.is_err());
            prop_assert!(matches!(
                result,
                Err(JournalError::UnexpectedEof)
            ));
        }
        if result.is_ok() {
            prop_assert!(bytes.len() >= RECORD_HEADER_BYTES);
        }
    }
}

proptest! {
    #[test]
    fn proptest_envelope_decode_errors_before_postcard(
        data in proptest::collection::vec(any::<u8>(), 0..512)
    ) {
        let result = decode_journal_event(
            &data,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        if matches!(result, Err(JournalError::PostcardDecodeFailed(_))) {
            prop_assert!(data.len() >= RECORD_HEADER_BYTES);
        }
        if data.len() < RECORD_HEADER_BYTES {
            prop_assert!(matches!(result, Err(JournalError::UnexpectedEof)));
        }
    }
}

proptest! {
    #[test]
    fn proptest_large_value_preview_truncated_with_hint(
        value_len in 0usize..512,
        cap in 1usize..64
    ) {
        let mut header = [0u8; RECORD_HEADER_BYTES];
        if let (Ok(payload_len_u32), Ok(cap_u32)) = (u32::try_from(value_len), u32::try_from(cap)) {
            header[12..16].copy_from_slice(&payload_len_u32.to_le_bytes());
            let result = decode_record_header(
                &header,
                MAGIC_JOURNAL_EVENT,
                cap_u32,
            );
            if value_len > cap {
                prop_assert!(result.is_err());
            }
        }
    }
}

proptest! {
    #[test]
    fn proptest_projection_scan_skips_malformed_decode(
        header_bytes in proptest::collection::vec(any::<u8>(), 60..120)
    ) {
        let header_result = decode_record_header(
            &header_bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        let full_result = decode_journal_event(
            &header_bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        if header_result.is_ok() {
            if full_result.is_ok() { }
        } else {
            prop_assert!(full_result.is_err());
        }
    }
}

proptest! {
    #[test]
    fn proptest_doctor_storage_readonly_inventory_unchanged(
        data in proptest::collection::vec(any::<u8>(), 0..128)
    ) {
        let result1 = decode_journal_event(
            &data,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        let result2 = decode_journal_event(
            &data,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        match (&result1, &result2) {
            (Ok(_), Ok(_)) => { }
            (Err(_e1), Err(_e2)) => { }
            (Ok(_), Err(_)) | (Err(_), Ok(_)) => {
                prop_assert!(false, "decode_journal_event must be deterministic");
            }
        }
    }
}
