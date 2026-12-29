#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use proptest::prelude::*;
use vb_core::{ActionId, RunId, StepIdx};
use vb_storage::FjallJournal;
use vb_storage::keys::{
    blob_key, compiled_ir_key, index_action_key, run_checkpoint_key, run_event_key, run_header_key,
    workflow_source_key,
};

const VALID_PREFIXES: &[u8] = &[0x01, 0x02, 0x10, 0x11, 0x12, 0x13, 0x20, 0x30, 0x31, 0x32];

const DIGEST_KEY_BYTES: usize = 33;
const JOURNAL_KEY_BYTES: usize = 17;
const RUN_ONLY_KEY_BYTES: usize = 9;
const INDEX_STATUS_KEY_BYTES: usize = 18;
const INDEX_WORKFLOW_KEY_BYTES: usize = 13;
const INDEX_ACTION_KEY_BYTES: usize = 13;

proptest! {
    #[test]
    fn prefix_distinctness(ix in 0usize..10_usize, jx in 0usize..10_usize) {
        prop_assume!(ix != jx, "must select two different indices");
        let a = *VALID_PREFIXES.get(ix).ok_or_else(|| TestCaseError::fail("prefix index"))?;
        let b = *VALID_PREFIXES.get(jx).ok_or_else(|| TestCaseError::fail("prefix index"))?;
        prop_assert_ne!(a, b, "any two distinct prefixes must differ");
    }
}

#[test]
fn all_prefixes_distinct_unit() {
    let prefixes = [0x01u8, 0x02, 0x10, 0x11, 0x12, 0x13, 0x20, 0x30, 0x31, 0x32];

    for (i, left) in prefixes.iter().enumerate() {
        for (offset, right) in prefixes.iter().skip(i.saturating_add(1)).enumerate() {
            let j = i.saturating_add(1).saturating_add(offset);
            assert_ne!(
                left, right,
                "PREFIX at indices {} and {} must differ: {:#04x} vs {:#04x}",
                i, j, left, right
            );
        }
    }
}

proptest! {
    #[test]
    fn bigendian_u64_ordering(a: u64, b: u64) {
        let a_bytes = a.to_be_bytes();
        let b_bytes = b.to_be_bytes();

        if a < b {
            prop_assert!(
                a_bytes < b_bytes,
                "a={} < b={} but bytes compare: {:?} >= {:?}",
                a, b, a_bytes.as_slice(), b_bytes.as_slice()
            );
        }
    }
}

proptest! {
    #[test]
    fn run_event_ordering(
        r1 in any::<u64>(),
        s1 in 0u64..u64::MAX,
        r2 in any::<u64>(),
        s2 in 0u64..u64::MAX,
    ) {
        prop_assume!(r1 != 0, "r1 must be non-zero (zero RunId is reserved)");
        prop_assume!(r2 != 0, "r2 must be non-zero (zero RunId is reserved)");
        let key1 = run_event_key(RunId::new(r1), vb_storage::types::EventSeq::new(s1))
            .map_err(|err| TestCaseError::fail(format!("run_event_key failed: {err}")))?;
        let key2 = run_event_key(RunId::new(r2), vb_storage::types::EventSeq::new(s2))
            .map_err(|err| TestCaseError::fail(format!("run_event_key failed: {err}")))?;

        let expected_ordering = r1 < r2 || (r1 == r2 && s1 < s2);

        if expected_ordering {
            prop_assert!(
                key1 < key2,
                "expected key1 < key2 but key1 >= key2 for (r1={}, s1={}) vs (r2={}, s2={})",
                r1, s1, r2, s2
            );
        }
    }
}

#[test]
fn max_sequence_ordering() -> Result<(), Box<dyn std::error::Error>> {
    let run = RunId::new(1);
    let key_max_minus_2 = run_event_key(
        run,
        vb_storage::types::EventSeq::new(u64::MAX.saturating_sub(2)),
    )?;
    let key_max_valid = run_event_key(
        run,
        vb_storage::types::EventSeq::new(u64::MAX.saturating_sub(1)),
    )?;
    let max_result = run_event_key(run, vb_storage::types::EventSeq::new(u64::MAX));

    ensure!(
        key_max_minus_2 < key_max_valid,
        "u64::MAX-2 key must sort before the largest valid sequence key"
    )?;
    ensure!(
        matches!(max_result, Err(vb_storage::JournalError::SequenceOverflow)),
        "u64::MAX is reserved and must be rejected"
    )?;
    try_assert_eq!(
        key_max_valid.get(9..17),
        Some(u64::MAX.saturating_sub(1).to_be_bytes().as_slice()),
        "seq portion of largest valid key must be u64::MAX-1 bytes"
    )?;
    Ok(())
}

#[test]
fn declared_keyspaces_count() {
    let keyspaces = FjallJournal::declared_keyspaces();
    assert_eq!(
        keyspaces.len(),
        13,
        "declared_keyspaces must return exactly 13 entries"
    );
}

#[test]
fn declared_keyspaces_contains_required_names() {
    let keyspaces = FjallJournal::declared_keyspaces();
    let required = [
        "workflow_source",
        "compiled_ir",
        "run_header",
        "run_inputs",
        "run_event",
        "run_snapshot",
        "run_checkpoint",
        "blob",
        "index_status",
        "index_workflow",
        "index_action",
        "emergency_deny",
        "artifact_acceptance",
    ];

    for name in required {
        assert!(
            keyspaces.contains(&name),
            "declared_keyspaces must contain '{}'",
            name
        );
    }
}

#[test]
fn declared_keyspaces_no_duplicates() {
    let keyspaces = FjallJournal::declared_keyspaces();
    let mut sorted = keyspaces.to_vec();
    sorted.sort();
    sorted.dedup();
    assert_eq!(
        sorted.len(),
        keyspaces.len(),
        "declared_keyspaces must not contain duplicates"
    );
}

#[test]
fn encode_determinism_workflow_source() -> Result<(), Box<dyn std::error::Error>> {
    let digest = [0xAB_u8; 32];
    let a = workflow_source_key(digest)?;
    let b = workflow_source_key(digest)?;
    try_assert_eq!(a, b, "workflow_source_key must be deterministic")?;
    Ok(())
}

#[test]
fn encode_determinism_compiled_ir() -> Result<(), Box<dyn std::error::Error>> {
    let digest = [0xCD_u8; 32];
    let a = compiled_ir_key(digest)?;
    let b = compiled_ir_key(digest)?;
    try_assert_eq!(a, b, "compiled_ir_key must be deterministic")?;
    Ok(())
}

#[test]
fn encode_determinism_run_header() -> Result<(), Box<dyn std::error::Error>> {
    let run = RunId::new(42);
    let a = run_header_key(run)?;
    let b = run_header_key(run)?;
    try_assert_eq!(a, b, "run_header_key must be deterministic")?;
    Ok(())
}

#[test]
fn encode_determinism_run_event() -> Result<(), Box<dyn std::error::Error>> {
    let run = RunId::new(7);
    let seq = vb_storage::types::EventSeq::new(3);
    let a = run_event_key(run, seq)?;
    let b = run_event_key(run, seq)?;
    try_assert_eq!(a, b, "run_event_key must be deterministic")?;
    Ok(())
}

#[test]
fn encode_determinism_blob() -> Result<(), Box<dyn std::error::Error>> {
    let digest = [0x33_u8; 32];
    let a = blob_key(digest)?;
    let b = blob_key(digest)?;
    try_assert_eq!(a, b, "blob_key must be deterministic")?;
    Ok(())
}

#[test]
fn encode_determinism_index_action() -> Result<(), Box<dyn std::error::Error>> {
    let action = ActionId::new(3);
    let run = RunId::new(30);
    let step = StepIdx::new(4);
    let a = index_action_key(action, run, step)?;
    let b = index_action_key(action, run, step)?;
    try_assert_eq!(a, b, "index_action_key must be deterministic")?;
    Ok(())
}

proptest! {
    #[test]
    fn cross_keyspace_non_collision(
        digest1: [u8; 32],
        digest2: [u8; 32],
        run: u64,
    ) {
        prop_assume!(run != 0, "run must be non-zero (zero RunId is reserved)");
        let run_id = RunId::new(run);
        let key_workflow = workflow_source_key(digest1)
            .map_err(|err| TestCaseError::fail(format!("workflow_source_key failed: {err}")))?;
        let key_compiled = compiled_ir_key(digest1)
            .map_err(|err| TestCaseError::fail(format!("compiled_ir_key failed: {err}")))?;
        let key_header = run_header_key(run_id)
            .map_err(|err| TestCaseError::fail(format!("run_header_key failed: {err}")))?;
        let key_event = run_event_key(run_id, vb_storage::types::EventSeq::new(0))
            .map_err(|err| TestCaseError::fail(format!("run_event_key failed: {err}")))?;
        let key_blob = blob_key(digest2)
            .map_err(|err| TestCaseError::fail(format!("blob_key failed: {err}")))?;

        let p_workflow = key_workflow.first().copied().ok_or_else(|| TestCaseError::fail("empty workflow key"))?;
        let p_compiled = key_compiled.first().copied().ok_or_else(|| TestCaseError::fail("empty compiled key"))?;
        let p_header = key_header.first().copied().ok_or_else(|| TestCaseError::fail("empty header key"))?;
        let p_event = key_event.first().copied().ok_or_else(|| TestCaseError::fail("empty event key"))?;
        let p_blob = key_blob.first().copied().ok_or_else(|| TestCaseError::fail("empty blob key"))?;

        prop_assert_ne!(p_workflow, p_compiled, "workflow vs compiled prefix");
        prop_assert_ne!(p_workflow, p_header, "workflow vs header prefix");
        prop_assert_ne!(p_workflow, p_event, "workflow vs event prefix");
        prop_assert_ne!(p_workflow, p_blob, "workflow vs blob prefix");
        prop_assert_ne!(p_compiled, p_header, "compiled vs header prefix");
        prop_assert_ne!(p_compiled, p_event, "compiled vs event prefix");
        prop_assert_ne!(p_compiled, p_blob, "compiled vs blob prefix");
        prop_assert_ne!(p_header, p_event, "header vs event prefix");
        prop_assert_ne!(p_header, p_blob, "header vs blob prefix");
        prop_assert_ne!(p_event, p_blob, "event vs blob prefix");
    }
}

#[test]
fn encode_exact_length_workflow_source() -> Result<(), Box<dyn std::error::Error>> {
    let key = workflow_source_key([0u8; 32])?;
    try_assert_eq!(
        key.len(),
        DIGEST_KEY_BYTES,
        "workflow_source key must be 33 bytes"
    )?;
    Ok(())
}

#[test]
fn encode_exact_length_compiled_ir() -> Result<(), Box<dyn std::error::Error>> {
    let key = compiled_ir_key([0u8; 32])?;
    try_assert_eq!(
        key.len(),
        DIGEST_KEY_BYTES,
        "compiled_ir key must be 33 bytes"
    )?;
    Ok(())
}

#[test]
fn encode_exact_length_run_header() -> Result<(), Box<dyn std::error::Error>> {
    let result = run_header_key(RunId::new(0));
    ensure!(
        matches!(result, Err(vb_storage::JournalError::InvalidRunId { run: r }) if r == RunId::new(0)),
        "run_header_key must reject zero RunId as InvalidRunId, got {:?}",
        result
    )?;
    let key = run_header_key(RunId::new(1))?;
    try_assert_eq!(
        key.len(),
        RUN_ONLY_KEY_BYTES,
        "run_header key must be 9 bytes"
    )?;
    Ok(())
}

#[test]
fn encode_exact_length_run_event() -> Result<(), Box<dyn std::error::Error>> {
    let result = run_event_key(RunId::new(0), vb_storage::types::EventSeq::new(0));
    ensure!(
        matches!(result, Err(vb_storage::JournalError::InvalidRunId { run: r }) if r == RunId::new(0)),
        "run_event_key must reject zero RunId as InvalidRunId, got {:?}",
        result
    )?;
    let key = run_event_key(RunId::new(1), vb_storage::types::EventSeq::new(0))?;
    try_assert_eq!(
        key.len(),
        JOURNAL_KEY_BYTES,
        "run_event key must be 17 bytes"
    )?;
    Ok(())
}

#[test]
fn encode_exact_length_blob() -> Result<(), Box<dyn std::error::Error>> {
    let key = blob_key([0u8; 32])?;
    try_assert_eq!(key.len(), DIGEST_KEY_BYTES, "blob key must be 33 bytes")?;
    Ok(())
}

#[test]
fn encode_exact_length_index_action() -> Result<(), Box<dyn std::error::Error>> {
    let result = index_action_key(ActionId::new(0), RunId::new(0), StepIdx::new(0));
    ensure!(
        matches!(result, Err(vb_storage::JournalError::InvalidRunId { run: r }) if r == RunId::new(0)),
        "index_action_key must reject zero RunId as InvalidRunId, got {:?}",
        result
    )?;
    let key = index_action_key(ActionId::new(0), RunId::new(1), StepIdx::new(0))?;
    try_assert_eq!(
        key.len(),
        INDEX_ACTION_KEY_BYTES,
        "index_action key must be 13 bytes"
    )?;
    Ok(())
}

proptest! {
    #[test]
    fn index_action_ordering(a1: u16, r1: u64, s1: u16, a2: u16, r2: u64, s2: u16) {
        prop_assume!(r1 != 0, "r1 must be non-zero (zero RunId is reserved)");
        prop_assume!(r2 != 0, "r2 must be non-zero (zero RunId is reserved)");
        let key1 = index_action_key(ActionId::new(a1), RunId::new(r1), StepIdx::new(s1))
            .map_err(|err| TestCaseError::fail(format!("index_action_key failed: {err}")))?;
        let key2 = index_action_key(ActionId::new(a2), RunId::new(r2), StepIdx::new(s2))
            .map_err(|err| TestCaseError::fail(format!("index_action_key failed: {err}")))?;

        let expected_ordering = a1 < a2
            || (a1 == a2 && r1 < r2)
            || (a1 == a2 && r1 == r2 && s1 < s2);

        if expected_ordering {
            prop_assert!(
                key1 < key2,
                "expected key1 < key2 but key1 >= key2 for (a1={}, r1={}, s1={}) vs (a2={}, r2={}, s2={})",
                a1, r1, s1, a2, r2, s2
            );
        }
    }
}

#[test]
fn smoke_test_module_loads() {
    assert_eq!(
        VALID_PREFIXES.len(),
        10,
        "must have exactly 10 valid prefixes"
    );
    assert_eq!(DIGEST_KEY_BYTES, 33, "DIGEST_KEY_BYTES must be 33");
    assert_eq!(JOURNAL_KEY_BYTES, 17, "JOURNAL_KEY_BYTES must be 17");
    assert_eq!(RUN_ONLY_KEY_BYTES, 9, "RUN_ONLY_KEY_BYTES must be 9");
    assert_eq!(
        INDEX_STATUS_KEY_BYTES, 18,
        "INDEX_STATUS_KEY_BYTES must be 18"
    );
    assert_eq!(
        INDEX_WORKFLOW_KEY_BYTES, 13,
        "INDEX_WORKFLOW_KEY_BYTES must be 13"
    );
    assert_eq!(
        INDEX_ACTION_KEY_BYTES, 13,
        "INDEX_ACTION_KEY_BYTES must be 13"
    );
}
