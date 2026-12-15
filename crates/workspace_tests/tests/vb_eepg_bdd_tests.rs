#![forbid(unsafe_code)]

use vb_core::{ActionId, RunId, SeqNo, StepIdx, WorkflowId};
use vb_storage::{
    JournalError, RecordKind,
    codec::{decode_record_header, encode_record},
    keys,
    types::EventSeq,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn make_header_with_kind(_kind: u16) -> Result<Vec<u8>, JournalError> {
    let event = vb_storage::JournalEvent::RunCancelled {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        attempt: 1,
        reason: None,
    };
    let valid_kind = RecordKind::RunAccepted;
    encode_record(
        vb_storage::constants::MAGIC_JOURNAL_EVENT,
        valid_kind,
        0,
        &event,
        vb_storage::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )
}

fn corrupt_kind_in_header(header: &mut [u8], new_kind: u16) -> Result<(), String> {
    header
        .get_mut(6..8)
        .ok_or_else(|| "header too short for kind field".to_owned())?
        .copy_from_slice(&new_kind.to_le_bytes());
    let crc_prefix = header
        .get(..vb_storage::constants::CRC_OFFSET)
        .ok_or_else(|| "header too short for crc prefix".to_owned())?;
    let checksum = crc32c::crc32c(crc_prefix);
    let crc_end = vb_storage::constants::CRC_OFFSET.saturating_add(4);
    header
        .get_mut(vb_storage::constants::CRC_OFFSET..crc_end)
        .ok_or_else(|| "header too short for crc field".to_owned())?
        .copy_from_slice(&checksum.to_le_bytes());
    Ok(())
}

fn key_byte(key: &[u8], idx: usize) -> Result<u8, String> {
    key.get(idx)
        .copied()
        .ok_or_else(|| format!("missing byte at index {idx} in key of len {}", key.len()))
}

fn key_slice(key: &[u8], range: std::ops::Range<usize>) -> Result<&[u8], String> {
    key.get(range.clone())
        .ok_or_else(|| format!("missing slice {range:?} in key of len {}", key.len()))
}

fn read_be_u16(key: &[u8], range: std::ops::Range<usize>) -> Result<u16, String> {
    let bytes: [u8; 2] = key_slice(key, range)?
        .try_into()
        .map_err(|e| format!("invalid u16 slice: {e}"))?;
    Ok(u16::from_be_bytes(bytes))
}

fn read_be_u32(key: &[u8], range: std::ops::Range<usize>) -> Result<u32, String> {
    let bytes: [u8; 4] = key_slice(key, range)?
        .try_into()
        .map_err(|e| format!("invalid u32 slice: {e}"))?;
    Ok(u32::from_be_bytes(bytes))
}

fn read_be_u64(key: &[u8], range: std::ops::Range<usize>) -> Result<u64, String> {
    let bytes: [u8; 8] = key_slice(key, range)?
        .try_into()
        .map_err(|e| format!("invalid u64 slice: {e}"))?;
    Ok(u64::from_be_bytes(bytes))
}

#[allow(dead_code)]
fn is_unknown_kind(kind: u16) -> bool {
    !matches!(kind, 1 | 2 | 3 | 10..=29 | 30 | 31 | 32 | 40 | 50)
}

mod run_id_roundtrip {
    use velvet_ballistics_workspace_tests::try_assert_eq;

    use super::*;

    #[test]
    fn run_header_key_preserves_run_id_bytes() -> TestResult {
        let run_id = RunId::new(0xDEAD_BEEF_CAFE_BABE);

        let key = keys::run_header_key(run_id)?;

        try_assert_eq!(
            key_byte(&key, 0)?,
            vb_storage::constants::PREFIX_RUN_HEADER,
            "prefix must be 0x10"
        )?;
        try_assert_eq!(
            key_slice(&key, 1..9)?,
            run_id.get().to_be_bytes(),
            "run_id bytes must be preserved in big-endian"
        )?;

        let recovered_run_id = RunId::new(read_be_u64(&key, 1..9)?);
        try_assert_eq!(recovered_run_id, run_id)?;
        Ok(())
    }

    #[test]
    fn run_header_key_prefix_is_0x10() -> TestResult {
        let run_id = RunId::new(1);

        let key = keys::run_header_key(run_id)?;

        try_assert_eq!(key_byte(&key, 0)?, 0x10, "prefix byte must be 0x10")?;
        try_assert_eq!(
            key_byte(&key, 0)?,
            vb_storage::constants::PREFIX_RUN_HEADER,
            "prefix must match constant"
        )?;
        Ok(())
    }

    #[test]
    fn run_header_key_zero_run_id() -> TestResult {
        let run_id = RunId::new(0);

        let result = keys::run_header_key(run_id);

        match result {
            Err(JournalError::InvalidRunId { run }) => {
                try_assert_eq!(run, RunId::new(0), "the run must round-trip back as zero")?;
            }
            other => {
                return Err(format!(
                    "expected JournalError::InvalidRunId for zero RunId, got {other:?}"
                )
                .into());
            }
        }
        Ok(())
    }

    #[test]
    fn run_header_key_max_run_id() -> TestResult {
        let run_id = RunId::new(u64::MAX);

        let key = keys::run_header_key(run_id)?;

        try_assert_eq!(
            key_slice(&key, 1..9)?,
            u64::MAX.to_be_bytes(),
            "max run_id must encode as all-0xFF bytes"
        )?;
        Ok(())
    }
}

mod workflow_id_roundtrip {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;

    #[test]
    fn index_workflow_key_preserves_workflow_id_bytes() -> TestResult {
        let workflow_id = WorkflowId::new(0x1234_5678);
        let run_id = RunId::new(0xAABB_CCDD_EEFF_0011);

        let key = keys::index_workflow_key(workflow_id, run_id)?;

        try_assert_eq!(
            key_byte(&key, 0)?,
            vb_storage::constants::PREFIX_INDEX_WORKFLOW,
            "prefix must be 0x31"
        )?;
        try_assert_eq!(
            key_slice(&key, 1..5)?,
            workflow_id.get().to_be_bytes(),
            "workflow_id bytes must be preserved in big-endian"
        )?;
        try_assert_eq!(
            key_slice(&key, 5..13)?,
            run_id.get().to_be_bytes(),
            "run_id bytes must be preserved in big-endian"
        )?;

        let recovered_workflow = WorkflowId::new(read_be_u32(&key, 1..5)?);
        let recovered_run_id = RunId::new(read_be_u64(&key, 5..13)?);
        try_assert_eq!(recovered_workflow, workflow_id)?;
        try_assert_eq!(recovered_run_id, run_id)?;
        Ok(())
    }

    #[test]
    fn index_workflow_key_lexicographic_ordering()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let run_id = RunId::new(42);
        let w1 = WorkflowId::new(100);
        let w2 = WorkflowId::new(200);

        let key1 = keys::index_workflow_key(w1, run_id)?;
        let key2 = keys::index_workflow_key(w2, run_id)?;

        ensure!(
            key1 < key2,
            "key(w1) must be less than key(w2) when w1 < w2"
        )?;
        Ok(())
    }

    #[test]
    fn index_workflow_key_zero_values() -> TestResult {
        let workflow_id = WorkflowId::new(0);
        let run_id = RunId::new(0);

        let result = keys::index_workflow_key(workflow_id, run_id);

        match result {
            Err(JournalError::InvalidRunId { run }) => {
                try_assert_eq!(run, RunId::new(0), "the run must round-trip back as zero")?;
            }
            other => {
                return Err(format!(
                    "expected JournalError::InvalidRunId for zero RunId, got {other:?}"
                )
                .into());
            }
        }
        Ok(())
    }

    #[test]
    fn index_workflow_key_zero_workflow_id() -> TestResult {
        let workflow_id = WorkflowId::new(0);
        let run_id = RunId::new(1);
        let key = keys::index_workflow_key(workflow_id, run_id)?;
        try_assert_eq!(
            key_slice(&key, 1..5)?,
            0u32.to_be_bytes(),
            "zero workflow_id must encode as all-zero bytes"
        )?;
        try_assert_eq!(
            key_slice(&key, 5..13)?,
            1u64.to_be_bytes(),
            "non-zero run_id bytes must encode as big-endian u64"
        )?;
        try_assert_eq!(key.len(), 13, "index_workflow_key must be 13 bytes")?;
        Ok(())
    }
}

mod action_ticket_key_roundtrip {
    use velvet_ballistics_workspace_tests::try_assert_eq;

    use super::*;

    #[test]
    fn index_action_key_preserves_all_fields() -> TestResult {
        let action_id = ActionId::new(0x1234);
        let run_id = RunId::new(0xDEAD_BEEF_CAFE_BABE);
        let step_idx = StepIdx::new(0x5678);

        let key = keys::index_action_key(action_id, run_id, step_idx)?;

        try_assert_eq!(
            key_byte(&key, 0)?,
            vb_storage::constants::PREFIX_INDEX_ACTION,
            "prefix must be 0x32"
        )?;
        try_assert_eq!(
            key_slice(&key, 1..3)?,
            action_id.get().to_be_bytes(),
            "action_id bytes must be preserved"
        )?;
        try_assert_eq!(
            key_slice(&key, 3..11)?,
            run_id.get().to_be_bytes(),
            "run_id bytes must be preserved"
        )?;
        try_assert_eq!(
            key_slice(&key, 11..13)?,
            step_idx.get().to_be_bytes(),
            "step_idx bytes must be preserved"
        )?;

        let recovered_action = ActionId::new(read_be_u16(&key, 1..3)?);
        let recovered_run_id = RunId::new(read_be_u64(&key, 3..11)?);
        let recovered_step = StepIdx::new(read_be_u16(&key, 11..13)?);
        try_assert_eq!(recovered_action, action_id)?;
        try_assert_eq!(recovered_run_id, run_id)?;
        try_assert_eq!(recovered_step, step_idx)?;
        Ok(())
    }

    #[test]
    fn index_action_key_max_values() -> TestResult {
        let action_id = ActionId::new(u16::MAX);
        let run_id = RunId::new(u64::MAX);
        let step_idx = StepIdx::new(u16::MAX);

        let key = keys::index_action_key(action_id, run_id, step_idx)?;

        try_assert_eq!(
            key_slice(&key, 1..3)?,
            u16::MAX.to_be_bytes(),
            "max action_id must encode as 0xFFFF"
        )?;
        try_assert_eq!(
            key_slice(&key, 3..11)?,
            u64::MAX.to_be_bytes(),
            "max run_id must encode as all 0xFF"
        )?;
        try_assert_eq!(
            key_slice(&key, 11..13)?,
            u16::MAX.to_be_bytes(),
            "max step_idx must encode as 0xFFFF"
        )?;
        Ok(())
    }
}

mod seqno_overflow_rejection {
    use super::*;

    #[test]
    fn seqno_overflow_returns_none() {
        let seq = SeqNo::new(u64::MAX);

        let result = seq.checked_add(1);

        assert!(result.is_none(), "u64::MAX + 1 must return None (overflow)");
    }

    #[test]
    fn seqno_add_exact_max_succeeds() {
        let seq = SeqNo::new(0);

        let result = seq.checked_add(u64::MAX);

        assert_eq!(
            result,
            Some(SeqNo::new(u64::MAX)),
            "0 + u64::MAX must equal u64::MAX"
        );
    }

    #[test]
    fn seqno_normal_addition_succeeds() {
        let seq = SeqNo::new(100);

        let result = seq.checked_add(50);

        assert_eq!(result, Some(SeqNo::new(150)), "100 + 50 must equal 150");
    }

    #[test]
    fn seqno_checked_add_associativity() {
        let a = SeqNo::new(100);
        let b = SeqNo::new(50);
        let c = SeqNo::new(25);

        let ab = a.checked_add(b.get()).and_then(|x| x.checked_add(c.get()));
        let ac = b
            .get()
            .checked_add(c.get())
            .and_then(|sum| a.checked_add(sum));

        assert_eq!(
            ab, ac,
            "checked_add must be associative for non-overflowing values"
        );
    }
}

mod unknown_record_kind_rejection {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;

    #[test]
    fn decode_rejects_unknown_record_kind() -> TestResult {
        let mut header = make_header_with_kind(255)?;
        corrupt_kind_in_header(&mut header, 255)?;

        let result = decode_record_header(
            &header,
            vb_storage::constants::MAGIC_JOURNAL_EVENT,
            vb_storage::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        match result {
            Err(JournalError::UnknownRecordKind { kind }) => {
                try_assert_eq!(kind, 255, "unknown kind must be 255")?;
            }
            other => return Err(format!("expected UnknownRecordKind(255), got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn decode_accepts_all_known_journal_event_kinds() -> TestResult {
        let known_journal_kinds: Vec<u16> = vec![
            10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 31, 38,
        ];

        for &kind in &known_journal_kinds {
            let mut header = make_header_with_kind(kind)?;
            corrupt_kind_in_header(&mut header, kind)?;

            let result = decode_record_header(
                &header,
                vb_storage::constants::MAGIC_JOURNAL_EVENT,
                vb_storage::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
            );

            ensure!(
                result.is_ok(),
                "known journal event kind {} must not be rejected, got {:?}",
                kind,
                result
            )?;
        }

        let kind38_header = make_header_with_kind(38)?;
        let mut kind38_corrupted = kind38_header;
        corrupt_kind_in_header(&mut kind38_corrupted, 38)?;
        let decoded = decode_record_header(
            &kind38_corrupted,
            vb_storage::constants::MAGIC_JOURNAL_EVENT,
            vb_storage::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        try_assert_eq!(
            decoded.record_kind,
            38,
            "kind 38 (PolicyDecision) must decode with record_kind 38, got {}",
            decoded.record_kind
        )?;

        Ok(())
    }

    #[test]
    fn is_known_record_kind_returns_true_for_valid_kinds() -> TestResult {
        let valid_kinds: Vec<u16> = vec![
            1, 2, 3, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28,
            29, 30, 31, 32, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51,
        ];
        for &kind in &valid_kinds {
            let mut header = make_header_with_kind(kind)?;
            corrupt_kind_in_header(&mut header, kind)?;

            let result = decode_record_header(
                &header,
                vb_storage::constants::MAGIC_JOURNAL_EVENT,
                vb_storage::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
            );

            ensure!(
                !matches!(result, Err(JournalError::UnknownRecordKind { .. })),
                "kind {} must be known (is_known_record_kind returned true), got {:?}",
                kind,
                result
            )?;
        }
        Ok(())
    }

    #[test]
    fn is_known_record_kind_returns_false_for_invalid_kinds() -> TestResult {
        let truly_unknown_kinds: Vec<u16> = vec![0, 5, 6, 7, 8, 9, 52, 53, 100, 255, 65535];
        for &kind in &truly_unknown_kinds {
            let mut header = make_header_with_kind(kind)?;
            corrupt_kind_in_header(&mut header, kind)?;

            let result = decode_record_header(
                &header,
                vb_storage::constants::MAGIC_JOURNAL_EVENT,
                vb_storage::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
            );

            ensure!(
                matches!(result, Err(JournalError::UnknownRecordKind { kind: k }) if k == kind),
                "kind {} must be unknown, got {:?}",
                kind,
                result
            )?;
        }

        let kind4_header = make_header_with_kind(4)?;
        let mut kind4_corrupted = kind4_header;
        corrupt_kind_in_header(&mut kind4_corrupted, 4)?;

        let result = decode_record_header(
            &kind4_corrupted,
            vb_storage::constants::MAGIC_JOURNAL_EVENT,
            vb_storage::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );

        ensure!(
            matches!(
                result,
                Err(JournalError::RecordKindFamilyMismatch {
                    magic: vb_storage::constants::MAGIC_JOURNAL_EVENT,
                    kind: 4
                })
            ),
            "kind 4 with journal magic must produce RecordKindFamilyMismatch, got {:?}",
            result
        )?;
        Ok(())
    }
}

mod record_kind_stable_ids {
    use super::*;

    #[test]
    fn record_kind_id_is_stable() {
        let variants = [
            RecordKind::WorkflowSource,
            RecordKind::CompiledIr,
            RecordKind::RunHeader,
            RecordKind::RunAccepted,
            RecordKind::StepStarted,
            RecordKind::SlotWritten,
            RecordKind::ActionScheduled,
            RecordKind::ActionCompleted,
            RecordKind::ActionFailed,
            RecordKind::WaitScheduled,
            RecordKind::AskScheduled,
            RecordKind::AskAnswered,
            RecordKind::AskTimedOut,
            RecordKind::RetryScheduled,
            RecordKind::StepFailed,
            RecordKind::RunCancelled,
            RecordKind::RunKilled,
            RecordKind::RunFinished,
            RecordKind::RunFailed,
            RecordKind::RunAdmission,
            RecordKind::RunResumed,
            RecordKind::RunRetried,
            RecordKind::RunAnswered,
            RecordKind::WaitResolved,
            RecordKind::ActionAbandoned,
            RecordKind::Snapshot,
            RecordKind::Blob,
            RecordKind::IndexUpdate,
        ];

        let ids: Vec<u16> = variants.iter().map(|v| v.id()).collect();
        let ids_again: Vec<u16> = variants.iter().map(|v| v.id()).collect();

        assert_eq!(
            ids, ids_again,
            "RecordKind.id() must be stable across invocations"
        );

        let mut sorted_ids = ids.clone();
        sorted_ids.sort();
        sorted_ids.dedup();
        assert_eq!(
            sorted_ids.len(),
            ids.len(),
            "all RecordKind IDs must be unique"
        );
    }

    #[test]
    fn record_kind_id_values_match_constants() {
        let kind = RecordKind::WorkflowSource;

        let id = kind.id();

        assert_eq!(id, 1, "WorkflowSource.id() must equal 1");
        assert_eq!(
            RecordKind::CompiledIr.id(),
            2,
            "CompiledIr.id() must equal 2"
        );
        assert_eq!(RecordKind::RunHeader.id(), 3, "RunHeader.id() must equal 3");
        assert_eq!(
            RecordKind::RunAccepted.id(),
            10,
            "RunAccepted.id() must equal 10"
        );
        assert_eq!(
            RecordKind::RunAnswered.id(),
            27,
            "RunAnswered.id() must equal 27"
        );
        assert_eq!(
            RecordKind::RunKilled.id(),
            28,
            "RunKilled.id() must equal 28"
        );
        assert_eq!(
            RecordKind::AskTimedOut.id(),
            29,
            "AskTimedOut.id() must equal 29"
        );
        assert_eq!(RecordKind::Snapshot.id(), 30, "Snapshot.id() must equal 30");
        assert_eq!(
            RecordKind::WaitResolved.id(),
            31,
            "WaitResolved.id() must equal 31"
        );
        assert_eq!(
            RecordKind::ActionAbandoned.id(),
            32,
            "ActionAbandoned.id() must equal 32"
        );
        assert_eq!(RecordKind::Blob.id(), 40, "Blob.id() must equal 40");
        assert_eq!(
            RecordKind::IndexUpdate.id(),
            50,
            "IndexUpdate.id() must equal 50"
        );
    }
}

mod storage_key_family_separation {
    use velvet_ballistics_workspace_tests::{try_assert_eq, try_assert_ne};

    use super::*;

    #[test]
    fn all_key_prefixes_are_distinct() -> TestResult {
        let run_id = RunId::new(1);
        let seq = EventSeq::new(1);
        let workflow_id = WorkflowId::new(1);
        let action_id = ActionId::new(1);
        let step_idx = StepIdx::new(1);
        let digest = [0u8; 32];

        let prefixes = [
            key_byte(&keys::run_header_key(run_id)?, 0)?,
            key_byte(&keys::run_event_key(run_id, seq)?, 0)?,
            key_byte(&keys::run_snapshot_key(run_id, seq)?, 0)?,
            key_byte(&keys::workflow_source_key(digest)?, 0)?,
            key_byte(&keys::compiled_ir_key(digest)?, 0)?,
            key_byte(&keys::blob_key(digest)?, 0)?,
            key_byte(
                &keys::index_status_key(vb_storage::types::IndexStatusState::Submitted, 0, run_id)?,
                0,
            )?,
            key_byte(&keys::index_workflow_key(workflow_id, run_id)?, 0)?,
            key_byte(&keys::index_action_key(action_id, run_id, step_idx)?, 0)?,
        ];

        for (i, &prefix_i) in prefixes.iter().enumerate() {
            for (j, &prefix_j) in prefixes.iter().enumerate().skip(i.saturating_add(1)) {
                try_assert_ne!(
                    prefix_i,
                    prefix_j,
                    "prefix at index {i} ({prefix_i:#04x}) must differ from prefix at index {j} ({prefix_j:#04x})",
                )?;
            }
        }
        Ok(())
    }

    #[test]
    fn run_family_prefixes_distinct() -> TestResult {
        let run_id = RunId::new(1);
        let seq = EventSeq::new(1);

        let header_prefix = key_byte(&keys::run_header_key(run_id)?, 0)?;
        let event_prefix = key_byte(&keys::run_event_key(run_id, seq)?, 0)?;
        let snapshot_prefix = key_byte(&keys::run_snapshot_key(run_id, seq)?, 0)?;

        try_assert_eq!(header_prefix, 0x10, "run_header prefix must be 0x10")?;
        try_assert_eq!(event_prefix, 0x11, "run_event prefix must be 0x11")?;
        try_assert_eq!(snapshot_prefix, 0x12, "run_snapshot prefix must be 0x12")?;
        try_assert_ne!(
            header_prefix,
            event_prefix,
            "header and event prefixes must differ"
        )?;
        try_assert_ne!(
            header_prefix,
            snapshot_prefix,
            "header and snapshot prefixes must differ"
        )?;
        try_assert_ne!(
            event_prefix,
            snapshot_prefix,
            "event and snapshot prefixes must differ"
        )?;
        Ok(())
    }
}

mod min_max_numeric_id_roundtrip {
    use velvet_ballistics_workspace_tests::try_assert_eq;

    use super::*;

    #[test]
    fn run_id_zero_roundtrip() -> TestResult {
        let run_id = RunId::new(0);

        let result = keys::run_header_key(run_id);

        match result {
            Err(JournalError::InvalidRunId { run }) => {
                try_assert_eq!(run, RunId::new(0))?;
            }
            other => {
                return Err(format!(
                    "expected JournalError::InvalidRunId for zero RunId, got {other:?}"
                )
                .into());
            }
        }
        Ok(())
    }

    #[test]
    fn run_id_nonzero_roundtrip() -> TestResult {
        let run_id = RunId::new(42);
        let key = keys::run_header_key(run_id)?;
        let decoded = RunId::new(read_be_u64(&key, 1..9)?);
        try_assert_eq!(decoded, run_id, "non-zero RunId must roundtrip correctly")?;
        Ok(())
    }

    #[test]
    fn run_id_max_roundtrip() -> TestResult {
        let run_id = RunId::new(u64::MAX);

        let key = keys::run_header_key(run_id)?;

        let decoded = RunId::new(read_be_u64(&key, 1..9)?);
        try_assert_eq!(decoded, run_id, "max RunId must roundtrip correctly")?;
        Ok(())
    }

    #[test]
    fn workflow_id_extents_roundtrip() -> TestResult {
        let run_id = RunId::new(42);
        let min_workflow = WorkflowId::new(0);
        let max_workflow = WorkflowId::new(u32::MAX);

        let key_min = keys::index_workflow_key(min_workflow, run_id)?;
        let key_max = keys::index_workflow_key(max_workflow, run_id)?;

        let decoded_min = WorkflowId::new(read_be_u32(&key_min, 1..5)?);
        let decoded_max = WorkflowId::new(read_be_u32(&key_max, 1..5)?);

        try_assert_eq!(
            decoded_min,
            min_workflow,
            "min WorkflowId must roundtrip correctly"
        )?;
        try_assert_eq!(
            decoded_max,
            max_workflow,
            "max WorkflowId must roundtrip correctly"
        )?;
        Ok(())
    }
}

mod integration_full_roundtrip {
    use velvet_ballistics_workspace_tests::try_assert_eq;

    use super::*;

    #[test]
    fn full_run_id_to_key_to_decode_roundtrip() -> TestResult {
        let original = RunId::new(0x1234_5678_ABCD_EF00);

        let key = keys::run_header_key(original)?;
        let recovered = RunId::new(read_be_u64(&key, 1..9)?);

        try_assert_eq!(recovered, original)?;
        Ok(())
    }

    #[test]
    fn full_workflow_id_index_key_roundtrip() -> TestResult {
        let workflow_id = WorkflowId::new(12345);
        let run_id = RunId::new(67890);

        let key = keys::index_workflow_key(workflow_id, run_id)?;

        let extracted_workflow = WorkflowId::new(read_be_u32(&key, 1..5)?);
        let extracted_run_id = RunId::new(read_be_u64(&key, 5..13)?);

        try_assert_eq!(extracted_workflow, workflow_id)?;
        try_assert_eq!(extracted_run_id, run_id)?;
        Ok(())
    }
}

mod e2e_fromstr_cold_path {
    use velvet_ballistics_workspace_tests::try_assert_eq;

    use vb_core::RunId;

    #[test]
    fn fromstr_max_u64_roundtrip() -> Result<(), String> {
        let s = "18446744073709551615";

        let run_id: RunId = s.parse().map_err(|e| format!("parse error: {e}"))?;

        try_assert_eq!(
            run_id.get(),
            18446744073709551615u64,
            "parsed max u64 must equal original value"
        )?;

        let key = vb_storage::keys::run_header_key(run_id).map_err(|e| e.to_string())?;
        try_assert_eq!(
            super::key_slice(&key, 1..9)?,
            18446744073709551615u64.to_be_bytes(),
            "key bytes must match max u64"
        )?;
        Ok(())
    }

    #[test]
    fn fromstr_zero_roundtrip() -> Result<(), String> {
        let s = "0";

        let run_id: RunId = s.parse().map_err(|e| format!("parse error: {e}"))?;

        try_assert_eq!(run_id.get(), 0u64, "parsed zero must equal 0")?;
        Ok(())
    }

    #[test]
    fn fromstr_rejects_empty() {
        let s = "";

        let result: Result<RunId, _> = s.parse();

        assert!(result.is_err(), "empty string must fail to parse");
    }

    #[test]
    fn fromstr_rejects_negative() {
        let s = "-1";

        let result: Result<RunId, _> = s.parse();

        assert!(result.is_err(), "negative string must fail to parse");
    }

    #[test]
    fn fromstr_rejects_overflow() {
        let s = "18446744073709551616";

        let result: Result<RunId, _> = s.parse();

        assert!(result.is_err(), "overflow string must fail to parse");
    }
}
