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

fn reject_zero_run<T: std::fmt::Debug>(result: Result<T, JournalError>) -> TestResult {
    match result {
        Err(JournalError::InvalidRunId { run }) if run == RunId::new(0) => Ok(()),
        other => Err(format!("expected InvalidRunId for zero run, got {other:?}").into()),
    }
}

fn collision<T: std::fmt::Debug>(result: Result<T, JournalError>) -> Result<(u8, u8), String> {
    match result {
        Err(JournalError::IndexStatusStateCollision { byte, min }) => Ok((byte, min)),
        other => Err(format!("expected IndexStatusStateCollision, got {other:?}")),
    }
}

#[test]
fn workflow_source_key_has_correct_prefix() -> TestResult {
    fn check(key: [u8; DIGEST_KEY_BYTES]) {
        assert_eq!(key[0], PREFIX_WORKFLOW_SOURCE);
    }
    let digest = [0xAB_u8; crate::constants::DIGEST_BYTES];
    let key = workflow_source_key(digest)?;
    check(key);
    Ok(())
}

#[test]
fn workflow_source_key_embeds_digest() -> TestResult {
    fn check(digest: [u8; crate::constants::DIGEST_BYTES], key: [u8; DIGEST_KEY_BYTES]) {
        assert_eq!(&key[1..], &digest[..]);
    }
    let digest = [0xCD_u8; crate::constants::DIGEST_BYTES];
    let key = workflow_source_key(digest)?;
    check(digest, key);
    Ok(())
}

#[test]
fn workflow_source_key_length() -> TestResult {
    fn check(key: [u8; DIGEST_KEY_BYTES]) {
        assert_eq!(key.len(), DIGEST_KEY_BYTES);
    }
    let digest = [0u8; crate::constants::DIGEST_BYTES];
    let key = workflow_source_key(digest)?;
    check(key);
    Ok(())
}

#[test]
fn compiled_ir_key_has_correct_prefix() -> TestResult {
    fn check(key: [u8; DIGEST_KEY_BYTES]) {
        assert_eq!(key[0], PREFIX_COMPILED_IR);
    }
    let digest = [0u8; crate::constants::DIGEST_BYTES];
    let key = compiled_ir_key(digest)?;
    check(key);
    Ok(())
}

#[test]
fn compiled_ir_key_preserves_digest_bytes() -> TestResult {
    fn check(digest: [u8; crate::constants::DIGEST_BYTES], key: [u8; DIGEST_KEY_BYTES]) {
        assert_eq!(&key[1..], &digest[..]);
    }
    let digest = [0xEF_u8; crate::constants::DIGEST_BYTES];
    let key = compiled_ir_key(digest)?;
    check(digest, key);
    Ok(())
}

#[test]
fn run_header_key_has_correct_prefix() -> TestResult {
    fn check(key: [u8; RUN_ONLY_KEY_BYTES]) {
        assert_eq!(key[0], PREFIX_RUN_HEADER);
    }
    let run = RunId::new(0);
    let result = run_header_key(run);
    reject_zero_run(result)?;
    let key = run_header_key(RunId::new(1))?;
    check(key);
    Ok(())
}

#[test]
fn run_header_key_encodes_run_id_big_endian() -> TestResult {
    fn check(key: [u8; RUN_ONLY_KEY_BYTES], expected: [u8; 8]) {
        assert_eq!(&key[1..9], &expected);
    }
    let run = RunId::new(0x0102_0304_0506_0708);
    let key = run_header_key(run)?;
    let expected = run.get().to_be_bytes();
    check(key, expected);
    Ok(())
}

#[test]
fn run_header_key_length() -> TestResult {
    fn check(key: [u8; RUN_ONLY_KEY_BYTES]) {
        assert_eq!(key.len(), RUN_ONLY_KEY_BYTES);
    }
    let key = run_header_key(RunId::new(42))?;
    check(key);
    Ok(())
}

#[test]
fn run_event_key_has_correct_prefix() -> TestResult {
    fn check(key: [u8; JOURNAL_KEY_BYTES]) {
        assert_eq!(key[0], PREFIX_RUN_EVENT);
    }
    let run = RunId::new(1);
    let seq = EventSeq::new(0);
    let key = run_event_key(run, seq)?;
    check(key);
    Ok(())
}

#[test]
fn run_event_key_encodes_run_and_seq_big_endian() -> TestResult {
    fn check(run: RunId, seq: EventSeq, key: [u8; JOURNAL_KEY_BYTES]) {
        assert_eq!(&key[1..9], &run.get().to_be_bytes());
        assert_eq!(&key[9..17], &seq.get().to_be_bytes());
    }
    let run = RunId::new(0xAABBCCDD_EEFF0011);
    let seq = EventSeq::new(0x1122_3344_5566_7788);
    let key = run_event_key(run, seq)?;
    check(run, seq, key);
    Ok(())
}

#[test]
fn run_event_key_length() -> TestResult {
    fn check(key: [u8; JOURNAL_KEY_BYTES]) {
        assert_eq!(key.len(), JOURNAL_KEY_BYTES);
    }
    let result = run_event_key(RunId::new(0), EventSeq::new(0));
    reject_zero_run(result)?;
    let key = run_event_key(RunId::new(1), EventSeq::new(0))?;
    check(key);
    Ok(())
}

#[test]
fn journal_key_matches_run_event_key() -> TestResult {
    fn check(a: [u8; JOURNAL_KEY_BYTES], b: [u8; JOURNAL_KEY_BYTES]) {
        assert_eq!(a, b);
    }
    let run = RunId::new(99);
    let seq = EventSeq::new(7);
    let a = run_event_key(run, seq)?;
    let b = journal_key(run, seq)?;
    check(a, b);
    Ok(())
}

#[test]
fn run_snapshot_key_has_correct_prefix() -> TestResult {
    fn check(key: [u8; JOURNAL_KEY_BYTES]) {
        assert_eq!(key[0], PREFIX_RUN_SNAPSHOT);
    }
    let run = RunId::new(5);
    let seq = EventSeq::new(3);
    let key = run_snapshot_key(run, seq)?;
    check(key);
    Ok(())
}

#[test]
fn run_snapshot_key_encodes_run_and_seq() -> TestResult {
    fn check(run: RunId, seq: EventSeq, key: [u8; JOURNAL_KEY_BYTES]) {
        assert_eq!(&key[1..9], &run.get().to_be_bytes());
        assert_eq!(&key[9..17], &seq.get().to_be_bytes());
    }
    let run = RunId::new(0x1234_5678_9ABC_DEF0);
    let seq = EventSeq::new(0xDEAD_BEEF_CAFE_BABE);
    let key = run_snapshot_key(run, seq)?;
    check(run, seq, key);
    Ok(())
}

#[test]
fn blob_key_has_correct_prefix() -> TestResult {
    fn check(key: [u8; DIGEST_KEY_BYTES]) {
        assert_eq!(key[0], PREFIX_BLOB);
    }
    let digest = [0u8; crate::constants::DIGEST_BYTES];
    let key = blob_key(digest)?;
    check(key);
    Ok(())
}

#[test]
fn blob_key_preserves_digest_bytes() -> TestResult {
    fn check(digest: [u8; crate::constants::DIGEST_BYTES], key: [u8; DIGEST_KEY_BYTES]) {
        assert_eq!(&key[1..], &digest[..]);
    }
    let digest = [0x42_u8; crate::constants::DIGEST_BYTES];
    let key = blob_key(digest)?;
    check(digest, key);
    Ok(())
}

#[test]
fn index_status_key_has_correct_prefix() -> TestResult {
    fn check(key: [u8; INDEX_STATUS_KEY_BYTES]) {
        assert_eq!(key[0], PREFIX_INDEX_STATUS);
    }
    let key = index_status_key(IndexStatusState::Submitted, 0, RunId::new(1))?;
    check(key);
    Ok(())
}

#[test]
fn index_status_key_encodes_state_timestamp_run() -> TestResult {
    fn check(
        state: IndexStatusState,
        timestamp: u64,
        run: RunId,
        key: [u8; INDEX_STATUS_KEY_BYTES],
    ) {
        assert_eq!(key[0], PREFIX_INDEX_STATUS);
        assert_eq!(key[1], state.to_u8());
        assert_eq!(&key[2..10], &timestamp.to_be_bytes());
        assert_eq!(&key[10..18], &run.get().to_be_bytes());
    }
    let state = IndexStatusState::Other(0x05);
    let timestamp: u64 = 0x0102_0304_0506_0708;
    let run = RunId::new(0xAABB_CCDD_EEFF_0011);
    let key = index_status_key(state, timestamp, run)?;
    check(state, timestamp, run, key);
    Ok(())
}

#[test]
fn index_status_key_length() -> TestResult {
    fn check(key: [u8; INDEX_STATUS_KEY_BYTES]) {
        assert_eq!(key.len(), INDEX_STATUS_KEY_BYTES);
    }
    let result = index_status_key(IndexStatusState::Submitted, 0, RunId::new(0));
    reject_zero_run(result)?;
    let key = index_status_key(IndexStatusState::Submitted, 0, RunId::new(1))?;
    check(key);
    Ok(())
}

#[test]
fn index_workflow_key_has_correct_prefix() -> TestResult {
    fn check(key: [u8; INDEX_WORKFLOW_KEY_BYTES]) {
        assert_eq!(key[0], PREFIX_INDEX_WORKFLOW);
    }
    let key = index_workflow_key(WorkflowId::new(1), RunId::new(1))?;
    check(key);
    Ok(())
}

#[test]
fn index_workflow_key_encodes_workflow_and_run() -> TestResult {
    fn check(workflow: WorkflowId, run: RunId, key: [u8; INDEX_WORKFLOW_KEY_BYTES]) {
        assert_eq!(&key[1..5], &workflow.get().to_be_bytes());
        assert_eq!(&key[5..13], &run.get().to_be_bytes());
    }
    let workflow = WorkflowId::new(0x12345678);
    let run = RunId::new(0xAABBCCDD_EEFF0011);
    let key = index_workflow_key(workflow, run)?;
    check(workflow, run, key);
    Ok(())
}

#[test]
fn index_workflow_key_length() -> TestResult {
    fn check(key: [u8; INDEX_WORKFLOW_KEY_BYTES]) {
        assert_eq!(key.len(), INDEX_WORKFLOW_KEY_BYTES);
    }
    let result = index_workflow_key(WorkflowId::new(0), RunId::new(0));
    reject_zero_run(result)?;
    let key = index_workflow_key(WorkflowId::new(0), RunId::new(1))?;
    check(key);
    Ok(())
}

#[test]
fn index_action_key_has_correct_prefix() -> TestResult {
    fn check(key: [u8; INDEX_ACTION_KEY_BYTES]) {
        assert_eq!(key[0], PREFIX_INDEX_ACTION);
    }
    let key = index_action_key(ActionId::new(1), RunId::new(1), vb_core::StepIdx::new(1))?;
    check(key);
    Ok(())
}

#[test]
fn index_action_key_encodes_action_run_step() -> TestResult {
    fn check(
        action: ActionId,
        run: RunId,
        step: vb_core::StepIdx,
        key: [u8; INDEX_ACTION_KEY_BYTES],
    ) {
        assert_eq!(&key[1..3], &action.get().to_be_bytes());
        assert_eq!(&key[3..11], &run.get().to_be_bytes());
        assert_eq!(&key[11..13], &step.get().to_be_bytes());
    }
    let action = ActionId::new(0x1234);
    let run = RunId::new(0xDEAD_BEEF_CAFE_BABE);
    let step = vb_core::StepIdx::new(0x5678);
    let key = index_action_key(action, run, step)?;
    check(action, run, step, key);
    Ok(())
}

#[test]
fn index_action_key_length() -> TestResult {
    fn check(key: [u8; INDEX_ACTION_KEY_BYTES]) {
        assert_eq!(key.len(), INDEX_ACTION_KEY_BYTES);
    }
    let result = index_action_key(ActionId::new(0), RunId::new(0), vb_core::StepIdx::new(0));
    reject_zero_run(result)?;
    let key = index_action_key(ActionId::new(0), RunId::new(1), vb_core::StepIdx::new(0))?;
    check(key);
    Ok(())
}

#[test]
fn encode_key_workflow_source_matches_typed_encoder() -> TestResult {
    fn check(generic: &[u8], typed: &[u8]) {
        assert_eq!(generic, typed);
    }
    let digest = [0x11_u8; crate::constants::DIGEST_BYTES];
    let typed = workflow_source_key(digest)?;
    let generic = encode_key(StorageKey::WorkflowSource { digest })?;
    check(&generic, &typed);
    Ok(())
}

#[test]
fn encode_key_compiled_ir_matches_typed_encoder() -> TestResult {
    fn check(generic: &[u8], typed: &[u8]) {
        assert_eq!(generic, typed);
    }
    let digest = [0x22_u8; crate::constants::DIGEST_BYTES];
    let typed = compiled_ir_key(digest)?;
    let generic = encode_key(StorageKey::CompiledIr { digest })?;
    check(&generic, &typed);
    Ok(())
}

#[test]
fn encode_key_run_header_matches_typed_encoder() -> TestResult {
    fn check(generic: &[u8], typed: &[u8]) {
        assert_eq!(generic, typed);
    }
    let run = RunId::new(42);
    let typed = run_header_key(run)?;
    let generic = encode_key(StorageKey::RunHeader { run })?;
    check(&generic, &typed);
    Ok(())
}

#[test]
fn encode_key_run_event_matches_typed_encoder() -> TestResult {
    fn check(generic: &[u8], typed: &[u8]) {
        assert_eq!(generic, typed);
    }
    let run = RunId::new(7);
    let seq = EventSeq::new(3);
    let typed = run_event_key(run, seq)?;
    let generic = encode_key(StorageKey::RunEvent { run, seq })?;
    check(&generic, &typed);
    Ok(())
}

#[test]
fn encode_key_run_snapshot_matches_typed_encoder() -> TestResult {
    fn check(generic: &[u8], typed: &[u8]) {
        assert_eq!(generic, typed);
    }
    let run = RunId::new(99);
    let seq = EventSeq::new(1);
    let typed = run_snapshot_key(run, seq)?;
    let generic = encode_key(StorageKey::RunSnapshot { run, seq })?;
    check(&generic, &typed);
    Ok(())
}

#[test]
fn encode_key_blob_matches_typed_encoder() -> TestResult {
    fn check(generic: &[u8], typed: &[u8]) {
        assert_eq!(generic, typed);
    }
    let digest = [0x33_u8; crate::constants::DIGEST_BYTES];
    let typed = blob_key(digest)?;
    let generic = encode_key(StorageKey::Blob { digest })?;
    check(&generic, &typed);
    Ok(())
}

#[test]
fn encode_key_index_status_matches_typed_encoder() -> TestResult {
    fn check(generic: &[u8], typed: &[u8]) {
        assert_eq!(generic, typed);
    }
    let state = IndexStatusState::Completed;
    let timestamp = 12345u64;
    let run = RunId::new(67);
    let typed = index_status_key(state, timestamp, run)?;
    let generic = encode_key(StorageKey::IndexStatus {
        state,
        timestamp,
        run,
    })?;
    check(&generic, &typed);
    Ok(())
}

#[test]
fn encode_key_index_workflow_matches_typed_encoder() -> TestResult {
    fn check(generic: &[u8], typed: &[u8]) {
        assert_eq!(generic, typed);
    }
    let workflow = WorkflowId::new(10);
    let run = RunId::new(20);
    let typed = index_workflow_key(workflow, run)?;
    let generic = encode_key(StorageKey::IndexWorkflow { workflow, run })?;
    check(&generic, &typed);
    Ok(())
}

#[test]
fn encode_key_index_action_matches_typed_encoder() -> TestResult {
    fn check(generic: &[u8], typed: &[u8]) {
        assert_eq!(generic, typed);
    }
    let action = ActionId::new(5);
    let run = RunId::new(30);
    let step = vb_core::StepIdx::new(2);
    let typed = index_action_key(action, run, step)?;
    let generic = encode_key(StorageKey::IndexAction { action, run, step })?;
    check(&generic, &typed);
    Ok(())
}

#[test]
fn all_digest_key_prefixes_are_distinct() -> TestResult {
    fn check(ws: [u8; DIGEST_KEY_BYTES], ci: [u8; DIGEST_KEY_BYTES], bl: [u8; DIGEST_KEY_BYTES]) {
        assert_ne!(ws[0], ci[0]);
        assert_ne!(ws[0], bl[0]);
        assert_ne!(ci[0], bl[0]);
    }
    let digest = [0u8; crate::constants::DIGEST_BYTES];
    let ws = workflow_source_key(digest)?;
    let ci = compiled_ir_key(digest)?;
    let bl = blob_key(digest)?;
    check(ws, ci, bl);
    Ok(())
}

#[test]
fn all_run_key_prefixes_are_distinct() -> TestResult {
    fn check(
        header: [u8; RUN_ONLY_KEY_BYTES],
        event: [u8; JOURNAL_KEY_BYTES],
        snapshot: [u8; JOURNAL_KEY_BYTES],
    ) {
        assert_ne!(header[0], event[0]);
        assert_ne!(header[0], snapshot[0]);
        assert_ne!(event[0], snapshot[0]);
    }
    let run = RunId::new(1);
    let seq = EventSeq::new(1);
    let header = run_header_key(run)?;
    let event = run_event_key(run, seq)?;
    let snapshot = run_snapshot_key(run, seq)?;
    check(header, event, snapshot);
    Ok(())
}

#[test]
fn key_encoding_is_deterministic() -> TestResult {
    struct Keys {
        workflow: [u8; DIGEST_KEY_BYTES],
        compiled: [u8; DIGEST_KEY_BYTES],
        header: [u8; RUN_ONLY_KEY_BYTES],
        event: [u8; JOURNAL_KEY_BYTES],
        snapshot: [u8; JOURNAL_KEY_BYTES],
        blob: [u8; DIGEST_KEY_BYTES],
        status_index: [u8; INDEX_STATUS_KEY_BYTES],
        workflow_index: [u8; INDEX_WORKFLOW_KEY_BYTES],
        action_index: [u8; INDEX_ACTION_KEY_BYTES],
    }

    fn encode_all() -> Result<Keys, JournalError> {
        let digest = [0xFF_u8; crate::constants::DIGEST_BYTES];
        let run = RunId::new(12345);
        let seq = EventSeq::new(67890);
        Ok(Keys {
            workflow: workflow_source_key(digest)?,
            compiled: compiled_ir_key(digest)?,
            header: run_header_key(run)?,
            event: run_event_key(run, seq)?,
            snapshot: run_snapshot_key(run, seq)?,
            blob: blob_key(digest)?,
            status_index: index_status_key(IndexStatusState::Submitted, 999, run)?,
            workflow_index: index_workflow_key(WorkflowId::new(42), run)?,
            action_index: index_action_key(ActionId::new(3), run, vb_core::StepIdx::new(4))?,
        })
    }

    fn check(first: &Keys, second: &Keys) {
        assert_eq!(first.workflow, second.workflow);
        assert_eq!(first.compiled, second.compiled);
        assert_eq!(first.header, second.header);
        assert_eq!(first.event, second.event);
        assert_eq!(first.snapshot, second.snapshot);
        assert_eq!(first.blob, second.blob);
        assert_eq!(first.status_index, second.status_index);
        assert_eq!(first.workflow_index, second.workflow_index);
        assert_eq!(first.action_index, second.action_index);
    }

    check(&encode_all()?, &encode_all()?);
    Ok(())
}

#[test]
fn run_header_key_with_zero_run_id() -> TestResult {
    let result = run_header_key(RunId::new(0));
    reject_zero_run(result)
}

#[test]
fn run_header_key_accepts_nonzero_run_id() -> TestResult {
    fn check(key: [u8; RUN_ONLY_KEY_BYTES]) {
        assert_eq!(key[0], PREFIX_RUN_HEADER);
    }
    let key = run_header_key(RunId::new(1))?;
    check(key);
    Ok(())
}

#[test]
fn run_header_key_with_max_run_id() -> TestResult {
    fn check(key: [u8; RUN_ONLY_KEY_BYTES]) {
        assert_eq!(&key[1..], &u64::MAX.to_be_bytes());
    }
    let run = RunId::new(u64::MAX);
    let key = run_header_key(run)?;
    check(key);
    Ok(())
}

#[test]
fn run_event_key_with_zero_seq() -> TestResult {
    fn check(key: [u8; JOURNAL_KEY_BYTES]) {
        assert_eq!(&key[9..], &0u64.to_be_bytes());
    }
    let key = run_event_key(RunId::new(1), EventSeq::new(0))?;
    check(key);
    Ok(())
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
    fn check(key: [u8; INDEX_STATUS_KEY_BYTES]) {
        assert_eq!(key[1], 0);
        assert_eq!(&key[2..10], &0u64.to_be_bytes());
        assert_eq!(&key[10..18], &1u64.to_be_bytes());
    }
    let key = index_status_key(IndexStatusState::Submitted, 0, RunId::new(1))?;
    check(key);
    Ok(())
}

#[test]
fn index_action_key_with_max_values() -> TestResult {
    fn check(key: [u8; INDEX_ACTION_KEY_BYTES]) {
        assert_eq!(&key[1..3], &u16::MAX.to_be_bytes());
        assert_eq!(&key[3..11], &u64::MAX.to_be_bytes());
        assert_eq!(&key[11..13], &u16::MAX.to_be_bytes());
    }
    let key = index_action_key(
        ActionId::new(u16::MAX),
        RunId::new(u64::MAX),
        vb_core::StepIdx::new(u16::MAX),
    )?;
    check(key);
    Ok(())
}

#[test]
fn different_digests_produce_different_keys() -> TestResult {
    fn check(a: [u8; DIGEST_KEY_BYTES], b: [u8; DIGEST_KEY_BYTES]) {
        assert_ne!(a, b);
    }
    let mut digest_a = [0u8; crate::constants::DIGEST_BYTES];
    digest_a[0] = 1;
    let mut digest_b = [0u8; crate::constants::DIGEST_BYTES];
    digest_b[0] = 2;
    let a = workflow_source_key(digest_a)?;
    let b = workflow_source_key(digest_b)?;
    check(a, b);
    Ok(())
}

#[test]
fn different_run_ids_produce_different_keys() -> TestResult {
    fn check(a: [u8; RUN_ONLY_KEY_BYTES], b: [u8; RUN_ONLY_KEY_BYTES]) {
        assert_ne!(a, b);
    }
    let a = run_header_key(RunId::new(1))?;
    let b = run_header_key(RunId::new(2))?;
    check(a, b);
    Ok(())
}

#[test]
fn different_sequences_produce_different_keys() -> TestResult {
    fn check(a: [u8; JOURNAL_KEY_BYTES], b: [u8; JOURNAL_KEY_BYTES]) {
        assert_ne!(a, b);
    }
    let run = RunId::new(10);
    let a = run_event_key(run, EventSeq::new(0))?;
    let b = run_event_key(run, EventSeq::new(1))?;
    check(a, b);
    Ok(())
}

#[test]
fn run_prefix_key_has_run_event_prefix() -> TestResult {
    fn check(prefix: [u8; RUN_ONLY_KEY_BYTES]) {
        assert_eq!(prefix[0], PREFIX_RUN_EVENT);
    }
    let run = RunId::new(42);
    let prefix = run_prefix_key(run)?;
    check(prefix);
    Ok(())
}

#[test]
fn run_prefix_key_encodes_run_id() -> TestResult {
    fn check(run: RunId, prefix: [u8; RUN_ONLY_KEY_BYTES]) {
        assert_eq!(&prefix[1..9], &run.get().to_be_bytes());
    }
    let run = RunId::new(0x0102_0304_0506_0708);
    let prefix = run_prefix_key(run)?;
    check(run, prefix);
    Ok(())
}

#[test]
fn run_prefix_key_is_9_bytes() -> TestResult {
    fn check(prefix: [u8; RUN_ONLY_KEY_BYTES]) {
        assert_eq!(prefix.len(), RUN_ONLY_KEY_BYTES);
    }
    let prefix = run_prefix_key(RunId::new(1))?;
    check(prefix);
    Ok(())
}

#[test]
fn run_prefix_key_rejects_zero_run_id() -> TestResult {
    let result = run_prefix_key(RunId::new(0));
    reject_zero_run(result)
}

#[test]
fn run_event_key_injectivity_distinct_pairs_produce_distinct_keys() -> TestResult {
    fn check(key_a1: [u8; JOURNAL_KEY_BYTES], key_b2: [u8; JOURNAL_KEY_BYTES]) {
        assert_ne!(key_a1, key_b2);
    }
    let run_a = RunId::new(1);
    let run_b = RunId::new(2);
    let seq_1 = EventSeq::new(1);
    let seq_2 = EventSeq::new(2);

    let key_a1 = run_event_key(run_a, seq_1)?;
    let key_b2 = run_event_key(run_b, seq_2)?;
    check(key_a1, key_b2);
    Ok(())
}

#[test]
fn run_event_key_differentiates_by_run_id_with_same_seq() -> TestResult {
    fn check(key_a: [u8; JOURNAL_KEY_BYTES], key_b: [u8; JOURNAL_KEY_BYTES]) {
        assert_ne!(key_a, key_b);
    }
    let run_a = RunId::new(1);
    let run_b = RunId::new(42);
    let seq = EventSeq::new(7);

    let key_a = run_event_key(run_a, seq)?;
    let key_b = run_event_key(run_b, seq)?;
    check(key_a, key_b);
    Ok(())
}

#[test]
fn run_event_key_differentiates_by_seq_with_same_run_id() -> TestResult {
    fn check(key_1: [u8; JOURNAL_KEY_BYTES], key_2: [u8; JOURNAL_KEY_BYTES]) {
        assert_ne!(key_1, key_2);
    }
    let run = RunId::new(5);
    let seq_1 = EventSeq::new(1);
    let seq_2 = EventSeq::new(999);

    let key_1 = run_event_key(run, seq_1)?;
    let key_2 = run_event_key(run, seq_2)?;
    check(key_1, key_2);
    Ok(())
}

#[test]
fn run_event_key_is_deterministic() -> TestResult {
    fn check(key1: [u8; JOURNAL_KEY_BYTES], key2: [u8; JOURNAL_KEY_BYTES]) {
        assert_eq!(key1, key2);
    }
    let run = RunId::new(7);
    let seq = EventSeq::new(3);

    let key1 = run_event_key(run, seq)?;
    let key2 = run_event_key(run, seq)?;
    check(key1, key2);
    Ok(())
}

#[test]
fn run_event_key_output_length_is_17_bytes() -> TestResult {
    fn check(key: [u8; JOURNAL_KEY_BYTES]) {
        assert_eq!(key.len(), JOURNAL_KEY_BYTES);
    }
    let run = RunId::new(u64::MAX);
    let seq = EventSeq::new(u64::MAX - 1);

    let key = run_event_key(run, seq)?;
    check(key);
    Ok(())
}

#[test]
fn index_status_key_rejects_other_state_in_collision_range() -> TestResult {
    fn check(submitted: (u8, u8), active: (u8, u8), completed: (u8, u8)) {
        assert_eq!(submitted.0, 0);
        assert_eq!(submitted.1, MIN_OTHER_STATUS_BYTE);
        assert_eq!(active.0, 1);
        assert_eq!(active.1, MIN_OTHER_STATUS_BYTE);
        assert_eq!(completed.0, 2);
        assert_eq!(completed.1, MIN_OTHER_STATUS_BYTE);
    }
    // The run ID error must take precedence over the colliding state byte.
    reject_zero_run(index_status_key(
        IndexStatusState::Other(0),
        0,
        RunId::new(0),
    ))?;
    let rejected = |byte| {
        collision(index_status_key(
            IndexStatusState::Other(byte),
            0,
            RunId::new(1),
        ))
    };
    check(rejected(0)?, rejected(1)?, rejected(2)?);
    Ok(())
}

#[test]
fn index_status_key_accepts_other_state_above_collision_range() -> TestResult {
    fn check(key: [u8; INDEX_STATUS_KEY_BYTES], byte: u8) {
        assert_eq!(key[1], byte);
    }
    for byte in MIN_OTHER_STATUS_BYTE..=u8::MAX {
        let key = index_status_key(IndexStatusState::Other(byte), 0, RunId::new(1))?;
        check(key, byte);
    }
    Ok(())
}

#[test]
fn to_u8_checked_accepts_named_variants() -> TestResult {
    fn check(submitted: u8, active: u8, completed: u8, low: u8, high: u8) {
        assert_eq!(submitted, 0);
        assert_eq!(active, 1);
        assert_eq!(completed, 2);
        assert_eq!(low, 3);
        assert_eq!(high, 255);
    }
    check(
        IndexStatusState::Submitted.to_u8_checked()?,
        IndexStatusState::Active.to_u8_checked()?,
        IndexStatusState::Completed.to_u8_checked()?,
        IndexStatusState::Other(3).to_u8_checked()?,
        IndexStatusState::Other(255).to_u8_checked()?,
    );
    Ok(())
}

#[test]
fn to_u8_checked_rejects_other_variants_in_collision_range() -> TestResult {
    fn check((byte, min): (u8, u8), expected: u8) {
        assert_eq!(byte, expected);
        assert_eq!(min, MIN_OTHER_STATUS_BYTE);
    }
    for byte in 0u8..MIN_OTHER_STATUS_BYTE {
        check(
            collision(IndexStatusState::Other(byte).to_u8_checked())?,
            byte,
        );
    }
    Ok(())
}

#[test]
fn key_lanes_and_snapshot_prefix() -> TestResult {
    use super::shape::{run_only_key, sequenced_run_key};
    use crate::trimming::helpers::snapshot_prefix_key;

    for lane in 0..8 {
        for digit in u8::MIN..=u8::MAX {
            let value = u64::from(digit).rotate_left(8 * (7 - lane));
            let run = RunId::new(value);
            let mut expected = [0u8; 9];
            *expected.first_mut().ok_or("missing prefix")? = 0x12;
            *expected
                .get_mut(usize::try_from(lane)? + 1)
                .ok_or("missing lane")? = digit;
            check_assert_eq!(snapshot_prefix_key(run), expected);
            if value == 0 {
                reject_zero_run(run_only_key(0x12, run))?;
                reject_zero_run(sequenced_run_key(0x12, run, EventSeq::MAX))?;
                continue;
            }
            check_assert_eq!(run_only_key(0x12, run)?, expected);
            let key = sequenced_run_key(0x12, run, EventSeq::new(!value))?;
            let mut reference = expected.to_vec();
            reference.extend(expected.iter().skip(1).map(|b| !b));
            check_assert_eq!(key.as_slice(), reference.as_slice());
            check_condition!(matches!(
                sequenced_run_key(0x12, run, EventSeq::MAX),
                Err(JournalError::SequenceOverflow)
            ));
        }
    }
    Ok(())
}
