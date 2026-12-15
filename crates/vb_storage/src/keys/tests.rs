use crate::JournalError;
use crate::constants::{
    DIGEST_KEY_BYTES, INDEX_ACTION_KEY_BYTES, INDEX_STATUS_KEY_BYTES, INDEX_WORKFLOW_KEY_BYTES,
    JOURNAL_KEY_BYTES, MIN_OTHER_STATUS_BYTE, PREFIX_BLOB, PREFIX_COMPILED_IR, PREFIX_INDEX_ACTION,
    PREFIX_INDEX_STATUS, PREFIX_INDEX_WORKFLOW, PREFIX_RUN_EVENT, PREFIX_RUN_HEADER,
    PREFIX_RUN_SNAPSHOT, PREFIX_WORKFLOW_SOURCE, RUN_ONLY_KEY_BYTES,
};
use crate::keys::{
    blob_key, compiled_ir_key, encode_key, index_action_key, index_status_key, index_workflow_key,
    journal_key, run_event_key, run_header_key, run_prefix_key, run_snapshot_key,
    workflow_source_key,
};
use crate::types::{EventSeq, IndexStatusState, StorageKey};
use vb_core::{ActionId, RunId, WorkflowId};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[track_caller]
fn compare<T: PartialEq + std::fmt::Debug>(actual: T, expected: T) -> TestResult {
    if actual != expected {
        return Err(format!(
            "{} expected {expected:?}, got {actual:?}",
            std::panic::Location::caller()
        )
        .into());
    }
    Ok(())
}

#[track_caller]
fn different<T: PartialEq + std::fmt::Debug>(left: T, right: T) -> TestResult {
    if left == right {
        return Err(format!(
            "{} expected distinct values, both were {left:?}",
            std::panic::Location::caller()
        )
        .into());
    }
    Ok(())
}

fn reject_zero_run<T: std::fmt::Debug>(result: Result<T, JournalError>) -> TestResult {
    match result {
        Err(JournalError::InvalidRunId { run }) if run == RunId::new(0) => Ok(()),
        other => Err(format!("expected InvalidRunId for zero run, got {other:?}").into()),
    }
}

fn check_collision<T: std::fmt::Debug>(
    result: Result<T, JournalError>,
    expected: u8,
) -> TestResult {
    match result {
        Err(JournalError::IndexStatusStateCollision { byte, min })
            if byte == expected && min == MIN_OTHER_STATUS_BYTE =>
        {
            Ok(())
        }
        other => {
            Err(format!("expected IndexStatusStateCollision for {expected}, got {other:?}").into())
        }
    }
}

#[test]
fn workflow_source_key_has_correct_prefix() -> TestResult {
    let digest = [0xAB_u8; crate::constants::DIGEST_BYTES];
    let key = workflow_source_key(digest)?;
    compare(key[0], PREFIX_WORKFLOW_SOURCE)
}

#[test]
fn workflow_source_key_embeds_digest() -> TestResult {
    let digest = [0xCD_u8; crate::constants::DIGEST_BYTES];
    let key = workflow_source_key(digest)?;
    compare(&key[1..], &digest[..])
}

#[test]
fn workflow_source_key_length() -> TestResult {
    let digest = [0u8; crate::constants::DIGEST_BYTES];
    let key = workflow_source_key(digest)?;
    compare(key.len(), DIGEST_KEY_BYTES)
}

#[test]
fn compiled_ir_key_has_correct_prefix() -> TestResult {
    let digest = [0u8; crate::constants::DIGEST_BYTES];
    let key = compiled_ir_key(digest)?;
    compare(key[0], PREFIX_COMPILED_IR)
}

#[test]
fn compiled_ir_key_preserves_digest_bytes() -> TestResult {
    let digest = [0xEF_u8; crate::constants::DIGEST_BYTES];
    let key = compiled_ir_key(digest)?;
    compare(&key[1..], &digest[..])
}

#[test]
fn run_header_key_has_correct_prefix() -> TestResult {
    let run = RunId::new(0);
    let result = run_header_key(run);
    reject_zero_run(result)?;
    let key = run_header_key(RunId::new(1))?;
    compare(key[0], PREFIX_RUN_HEADER)
}

#[test]
fn run_header_key_encodes_run_id_big_endian() -> TestResult {
    let run = RunId::new(0x0102_0304_0506_0708);
    let key = run_header_key(run)?;
    let expected = run.get().to_be_bytes();
    compare(&key[1..9], &expected)
}

#[test]
fn run_header_key_length() -> TestResult {
    let key = run_header_key(RunId::new(42))?;
    compare(key.len(), RUN_ONLY_KEY_BYTES)
}

#[test]
fn run_event_key_has_correct_prefix() -> TestResult {
    let run = RunId::new(1);
    let seq = EventSeq::new(0);
    let key = run_event_key(run, seq)?;
    compare(key[0], PREFIX_RUN_EVENT)
}

#[test]
fn run_event_key_encodes_run_and_seq_big_endian() -> TestResult {
    let run = RunId::new(0xAABBCCDD_EEFF0011);
    let seq = EventSeq::new(0x1122_3344_5566_7788);
    let key = run_event_key(run, seq)?;
    compare(&key[1..9], &run.get().to_be_bytes())?;
    compare(&key[9..17], &seq.get().to_be_bytes())
}

#[test]
fn run_event_key_length() -> TestResult {
    let result = run_event_key(RunId::new(0), EventSeq::new(0));
    reject_zero_run(result)?;
    let key = run_event_key(RunId::new(1), EventSeq::new(0))?;
    compare(key.len(), JOURNAL_KEY_BYTES)
}

#[test]
fn journal_key_matches_run_event_key() -> TestResult {
    let run = RunId::new(99);
    let seq = EventSeq::new(7);
    let a = run_event_key(run, seq)?;
    let b = journal_key(run, seq)?;
    compare(a, b)
}

#[test]
fn run_snapshot_key_has_correct_prefix() -> TestResult {
    let run = RunId::new(5);
    let seq = EventSeq::new(3);
    let key = run_snapshot_key(run, seq)?;
    compare(key[0], PREFIX_RUN_SNAPSHOT)
}

#[test]
fn run_snapshot_key_encodes_run_and_seq() -> TestResult {
    let run = RunId::new(0x1234_5678_9ABC_DEF0);
    let seq = EventSeq::new(0xDEAD_BEEF_CAFE_BABE);
    let key = run_snapshot_key(run, seq)?;
    compare(&key[1..9], &run.get().to_be_bytes())?;
    compare(&key[9..17], &seq.get().to_be_bytes())
}

#[test]
fn blob_key_has_correct_prefix() -> TestResult {
    let digest = [0u8; crate::constants::DIGEST_BYTES];
    let key = blob_key(digest)?;
    compare(key[0], PREFIX_BLOB)
}

#[test]
fn blob_key_preserves_digest_bytes() -> TestResult {
    let digest = [0x42_u8; crate::constants::DIGEST_BYTES];
    let key = blob_key(digest)?;
    compare(&key[1..], &digest[..])
}

#[test]
fn index_status_key_has_correct_prefix() -> TestResult {
    let key = index_status_key(IndexStatusState::Submitted, 0, RunId::new(1))?;
    compare(key[0], PREFIX_INDEX_STATUS)
}

#[test]
fn index_status_key_encodes_state_timestamp_run() -> TestResult {
    let state = IndexStatusState::Other(0x05);
    let timestamp: u64 = 0x0102_0304_0506_0708;
    let run = RunId::new(0xAABB_CCDD_EEFF_0011);
    let key = index_status_key(state, timestamp, run)?;
    compare(key[0], PREFIX_INDEX_STATUS)?;
    compare(key[1], state.to_u8())?;
    compare(&key[2..10], &timestamp.to_be_bytes())?;
    compare(&key[10..18], &run.get().to_be_bytes())
}

#[test]
fn index_status_key_length() -> TestResult {
    let result = index_status_key(IndexStatusState::Submitted, 0, RunId::new(0));
    reject_zero_run(result)?;
    let key = index_status_key(IndexStatusState::Submitted, 0, RunId::new(1))?;
    compare(key.len(), INDEX_STATUS_KEY_BYTES)
}

#[test]
fn index_workflow_key_has_correct_prefix() -> TestResult {
    let key = index_workflow_key(WorkflowId::new(1), RunId::new(1))?;
    compare(key[0], PREFIX_INDEX_WORKFLOW)
}

#[test]
fn index_workflow_key_encodes_workflow_and_run() -> TestResult {
    let workflow = WorkflowId::new(0x12345678);
    let run = RunId::new(0xAABBCCDD_EEFF0011);
    let key = index_workflow_key(workflow, run)?;
    compare(&key[1..5], &workflow.get().to_be_bytes())?;
    compare(&key[5..13], &run.get().to_be_bytes())
}

#[test]
fn index_workflow_key_length() -> TestResult {
    let result = index_workflow_key(WorkflowId::new(0), RunId::new(0));
    reject_zero_run(result)?;
    let key = index_workflow_key(WorkflowId::new(0), RunId::new(1))?;
    compare(key.len(), INDEX_WORKFLOW_KEY_BYTES)
}

#[test]
fn index_action_key_has_correct_prefix() -> TestResult {
    let key = index_action_key(ActionId::new(1), RunId::new(1), vb_core::StepIdx::new(1))?;
    compare(key[0], PREFIX_INDEX_ACTION)
}

#[test]
fn index_action_key_encodes_action_run_step() -> TestResult {
    let action = ActionId::new(0x1234);
    let run = RunId::new(0xDEAD_BEEF_CAFE_BABE);
    let step = vb_core::StepIdx::new(0x5678);
    let key = index_action_key(action, run, step)?;
    compare(&key[1..3], &action.get().to_be_bytes())?;
    compare(&key[3..11], &run.get().to_be_bytes())?;
    compare(&key[11..13], &step.get().to_be_bytes())
}

#[test]
fn index_action_key_length() -> TestResult {
    let result = index_action_key(ActionId::new(0), RunId::new(0), vb_core::StepIdx::new(0));
    reject_zero_run(result)?;
    let key = index_action_key(ActionId::new(0), RunId::new(1), vb_core::StepIdx::new(0))?;
    compare(key.len(), INDEX_ACTION_KEY_BYTES)
}

#[test]
fn encode_key_workflow_source_matches_typed_encoder() -> TestResult {
    let digest = [0x11_u8; crate::constants::DIGEST_BYTES];
    let typed = workflow_source_key(digest)?;
    let generic = encode_key(StorageKey::WorkflowSource { digest })?;
    compare(generic.as_slice(), typed.as_slice())
}

#[test]
fn encode_key_compiled_ir_matches_typed_encoder() -> TestResult {
    let digest = [0x22_u8; crate::constants::DIGEST_BYTES];
    let typed = compiled_ir_key(digest)?;
    let generic = encode_key(StorageKey::CompiledIr { digest })?;
    compare(generic.as_slice(), typed.as_slice())
}

#[test]
fn encode_key_run_header_matches_typed_encoder() -> TestResult {
    let run = RunId::new(42);
    let typed = run_header_key(run)?;
    let generic = encode_key(StorageKey::RunHeader { run })?;
    compare(generic.as_slice(), typed.as_slice())
}

#[test]
fn encode_key_run_event_matches_typed_encoder() -> TestResult {
    let run = RunId::new(7);
    let seq = EventSeq::new(3);
    let typed = run_event_key(run, seq)?;
    let generic = encode_key(StorageKey::RunEvent { run, seq })?;
    compare(generic.as_slice(), typed.as_slice())
}

#[test]
fn encode_key_run_snapshot_matches_typed_encoder() -> TestResult {
    let run = RunId::new(99);
    let seq = EventSeq::new(1);
    let typed = run_snapshot_key(run, seq)?;
    let generic = encode_key(StorageKey::RunSnapshot { run, seq })?;
    compare(generic.as_slice(), typed.as_slice())
}

#[test]
fn encode_key_blob_matches_typed_encoder() -> TestResult {
    let digest = [0x33_u8; crate::constants::DIGEST_BYTES];
    let typed = blob_key(digest)?;
    let generic = encode_key(StorageKey::Blob { digest })?;
    compare(generic.as_slice(), typed.as_slice())
}

#[test]
fn encode_key_index_status_matches_typed_encoder() -> TestResult {
    let state = IndexStatusState::Completed;
    let timestamp = 12345u64;
    let run = RunId::new(67);
    let typed = index_status_key(state, timestamp, run)?;
    let generic = encode_key(StorageKey::IndexStatus {
        state,
        timestamp,
        run,
    })?;
    compare(generic.as_slice(), typed.as_slice())
}

#[test]
fn encode_key_index_workflow_matches_typed_encoder() -> TestResult {
    let workflow = WorkflowId::new(10);
    let run = RunId::new(20);
    let typed = index_workflow_key(workflow, run)?;
    let generic = encode_key(StorageKey::IndexWorkflow { workflow, run })?;
    compare(generic.as_slice(), typed.as_slice())
}

#[test]
fn encode_key_index_action_matches_typed_encoder() -> TestResult {
    let action = ActionId::new(5);
    let run = RunId::new(30);
    let step = vb_core::StepIdx::new(2);
    let typed = index_action_key(action, run, step)?;
    let generic = encode_key(StorageKey::IndexAction { action, run, step })?;
    compare(generic.as_slice(), typed.as_slice())
}

#[test]
fn all_digest_key_prefixes_are_distinct() -> TestResult {
    let digest = [0u8; crate::constants::DIGEST_BYTES];
    let ws = workflow_source_key(digest)?;
    let ci = compiled_ir_key(digest)?;
    let bl = blob_key(digest)?;
    different(ws[0], ci[0])?;
    different(ws[0], bl[0])?;
    different(ci[0], bl[0])
}

#[test]
fn all_run_key_prefixes_are_distinct() -> TestResult {
    let run = RunId::new(1);
    let seq = EventSeq::new(1);
    let header = run_header_key(run)?;
    let event = run_event_key(run, seq)?;
    let snapshot = run_snapshot_key(run, seq)?;
    different(header[0], event[0])?;
    different(header[0], snapshot[0])?;
    different(event[0], snapshot[0])
}

#[test]
fn key_encoding_is_deterministic() -> TestResult {
    let digest = [0xFF_u8; crate::constants::DIGEST_BYTES];
    let run = RunId::new(12345);
    let seq = EventSeq::new(67890);

    compare(workflow_source_key(digest)?, workflow_source_key(digest)?)?;
    compare(compiled_ir_key(digest)?, compiled_ir_key(digest)?)?;
    compare(run_header_key(run)?, run_header_key(run)?)?;
    compare(run_event_key(run, seq)?, run_event_key(run, seq)?)?;
    compare(run_snapshot_key(run, seq)?, run_snapshot_key(run, seq)?)?;
    compare(blob_key(digest)?, blob_key(digest)?)?;
    compare(
        index_status_key(IndexStatusState::Submitted, 999, run)?,
        index_status_key(IndexStatusState::Submitted, 999, run)?,
    )?;
    compare(
        index_workflow_key(WorkflowId::new(42), run)?,
        index_workflow_key(WorkflowId::new(42), run)?,
    )?;
    compare(
        index_action_key(ActionId::new(3), run, vb_core::StepIdx::new(4))?,
        index_action_key(ActionId::new(3), run, vb_core::StepIdx::new(4))?,
    )
}

#[test]
fn run_header_key_with_zero_run_id() -> TestResult {
    let result = run_header_key(RunId::new(0));
    reject_zero_run(result)
}

#[test]
fn run_header_key_accepts_nonzero_run_id() -> TestResult {
    let key = run_header_key(RunId::new(1))?;
    compare(key[0], PREFIX_RUN_HEADER)
}

#[test]
fn run_header_key_with_max_run_id() -> TestResult {
    let run = RunId::new(u64::MAX);
    let key = run_header_key(run)?;
    compare(&key[1..], &u64::MAX.to_be_bytes())
}

#[test]
fn run_event_key_with_zero_seq() -> TestResult {
    let key = run_event_key(RunId::new(1), EventSeq::new(0))?;
    compare(&key[9..], &0u64.to_be_bytes())
}

#[test]
fn run_event_key_rejects_event_seq_max_sentinel() -> TestResult {
    let result = run_event_key(RunId::new(u64::MAX), EventSeq::new(u64::MAX));
    match result {
        Err(JournalError::SequenceOverflow) => Ok(()),
        other => Err(format!("expected SequenceOverflow for EventSeq::MAX, got {other:?}").into()),
    }
}

#[test]
fn index_status_key_with_zero_values() -> TestResult {
    let result = index_status_key(IndexStatusState::Submitted, 0, RunId::new(0));
    reject_zero_run(result)
}

#[test]
fn index_status_key_with_zero_state_and_timestamp_nonzero_run() -> TestResult {
    let key = index_status_key(IndexStatusState::Submitted, 0, RunId::new(1))?;
    compare(key[1], 0)?;
    compare(&key[2..10], &0u64.to_be_bytes())?;
    compare(&key[10..18], &1u64.to_be_bytes())
}

#[test]
fn index_action_key_with_max_values() -> TestResult {
    let key = index_action_key(
        ActionId::new(u16::MAX),
        RunId::new(u64::MAX),
        vb_core::StepIdx::new(u16::MAX),
    )?;
    compare(&key[1..3], &u16::MAX.to_be_bytes())?;
    compare(&key[3..11], &u64::MAX.to_be_bytes())?;
    compare(&key[11..13], &u16::MAX.to_be_bytes())
}

#[test]
fn different_digests_produce_different_keys() -> TestResult {
    let mut digest_a = [0u8; crate::constants::DIGEST_BYTES];
    digest_a[0] = 1;
    let mut digest_b = [0u8; crate::constants::DIGEST_BYTES];
    digest_b[0] = 2;
    different(
        workflow_source_key(digest_a)?,
        workflow_source_key(digest_b)?,
    )
}

#[test]
fn different_run_ids_produce_different_keys() -> TestResult {
    let a = run_header_key(RunId::new(1))?;
    let b = run_header_key(RunId::new(2))?;
    different(a, b)
}

#[test]
fn different_sequences_produce_different_keys() -> TestResult {
    let run = RunId::new(10);
    let a = run_event_key(run, EventSeq::new(0))?;
    let b = run_event_key(run, EventSeq::new(1))?;
    different(a, b)
}

#[test]
fn run_prefix_key_has_run_event_prefix() -> TestResult {
    let run = RunId::new(42);
    let prefix = run_prefix_key(run)?;
    compare(prefix[0], PREFIX_RUN_EVENT)
}

#[test]
fn run_prefix_key_encodes_run_id() -> TestResult {
    let run = RunId::new(0x0102_0304_0506_0708);
    let prefix = run_prefix_key(run)?;
    compare(&prefix[1..9], &run.get().to_be_bytes())
}

#[test]
fn run_prefix_key_is_9_bytes() -> TestResult {
    let prefix = run_prefix_key(RunId::new(1))?;
    compare(prefix.len(), RUN_ONLY_KEY_BYTES)
}

#[test]
fn run_prefix_key_rejects_zero_run_id() -> TestResult {
    let result = run_prefix_key(RunId::new(0));
    reject_zero_run(result)
}

#[test]
fn run_event_key_injectivity_distinct_pairs_produce_distinct_keys() -> TestResult {
    let run_a = RunId::new(1);
    let run_b = RunId::new(2);
    let seq_1 = EventSeq::new(1);
    let seq_2 = EventSeq::new(2);

    let key_a1 = run_event_key(run_a, seq_1)?;
    let key_b2 = run_event_key(run_b, seq_2)?;

    different(key_a1, key_b2)
}

#[test]
fn run_event_key_differentiates_by_run_id_with_same_seq() -> TestResult {
    let run_a = RunId::new(1);
    let run_b = RunId::new(42);
    let seq = EventSeq::new(7);

    let key_a = run_event_key(run_a, seq)?;
    let key_b = run_event_key(run_b, seq)?;

    different(key_a, key_b)
}

#[test]
fn run_event_key_differentiates_by_seq_with_same_run_id() -> TestResult {
    let run = RunId::new(5);
    let seq_1 = EventSeq::new(1);
    let seq_2 = EventSeq::new(999);

    let key_1 = run_event_key(run, seq_1)?;
    let key_2 = run_event_key(run, seq_2)?;

    different(key_1, key_2)
}

#[test]
fn run_event_key_is_deterministic() -> TestResult {
    let run = RunId::new(7);
    let seq = EventSeq::new(3);

    let key1 = run_event_key(run, seq)?;
    let key2 = run_event_key(run, seq)?;

    compare(key1, key2)
}

#[test]
fn run_event_key_output_length_is_17_bytes() -> TestResult {
    let run = RunId::new(u64::MAX);
    let seq = EventSeq::new(u64::MAX - 1);

    let key = run_event_key(run, seq)?;
    compare(key.len(), JOURNAL_KEY_BYTES)
}

#[test]
fn index_status_key_rejects_other_state_in_collision_range() -> TestResult {
    // The run ID error must take precedence over the colliding state byte.
    reject_zero_run(index_status_key(
        IndexStatusState::Other(0),
        0,
        RunId::new(0),
    ))?;
    for byte in [0, 1, 2] {
        check_collision(
            index_status_key(IndexStatusState::Other(byte), 0, RunId::new(1)),
            byte,
        )?;
    }
    Ok(())
}

#[test]
fn index_status_key_accepts_other_state_above_collision_range() -> TestResult {
    for byte in MIN_OTHER_STATUS_BYTE..=u8::MAX {
        let key = index_status_key(IndexStatusState::Other(byte), 0, RunId::new(1))?;
        compare(key[1], byte)?;
    }
    Ok(())
}

#[test]
fn to_u8_checked_accepts_named_variants() -> TestResult {
    compare(IndexStatusState::Submitted.to_u8_checked()?, 0)?;
    compare(IndexStatusState::Active.to_u8_checked()?, 1)?;
    compare(IndexStatusState::Completed.to_u8_checked()?, 2)?;
    compare(IndexStatusState::Other(3).to_u8_checked()?, 3)?;
    compare(IndexStatusState::Other(255).to_u8_checked()?, 255)
}

#[test]
fn to_u8_checked_rejects_other_variants_in_collision_range() -> TestResult {
    for byte in 0u8..MIN_OTHER_STATUS_BYTE {
        check_collision(IndexStatusState::Other(byte).to_u8_checked(), byte)?;
    }
    Ok(())
}
