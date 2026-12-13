use super::{checked_arena_count, compute_blob_limit, preflight, validate_blob};
use crate::ids::StepIdx;
use crate::root_bundle::errors::OwnedRootBundleError;
use crate::value_store::ValueStoreCheckpointV1;
use crate::workflow::{CompiledWorkflow, ResourceContract, WorkflowParts};

fn workflow() -> CompiledWorkflow {
    CompiledWorkflow::from_parts_unchecked(WorkflowParts {
        name: "validation-fixture".into(),
        digest: crate::ids::WorkflowDigest::from_bytes([7; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: Box::new([]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
        input_slots: Box::new([]),
    })
}

fn checkpoint(max_arena_entries: u64) -> ValueStoreCheckpointV1 {
    ValueStoreCheckpointV1 {
        symbols: Vec::new(),
        lists: Vec::new(),
        list_taints: Vec::new(),
        objects: Vec::new(),
        blobs: Vec::new(),
        max_arena_entries,
    }
}

const MAX_BLOB: u64 = 16_777_216;

#[test]
fn blob_limit_keeps_a_cap_below_the_maximum() {
    assert_eq!(compute_blob_limit(100).ok(), Some(100));
}

#[test]
fn blob_limit_is_clamped_to_the_maximum() {
    assert_eq!(compute_blob_limit(MAX_BLOB).ok(), Some(MAX_BLOB));
    assert_eq!(compute_blob_limit(MAX_BLOB + 1).ok(), Some(MAX_BLOB));
}

#[test]
fn blob_at_limit_is_accepted() {
    assert!(validate_blob(&[0_u8; 4], 0, 4).is_ok());
}

#[test]
fn blob_over_limit_reports_length_and_limit() {
    assert!(matches!(
        validate_blob(&[0_u8; 5], 0, 4).err(),
        Some(OwnedRootBundleError::BlobLimit {
            len: 5,
            limit: 4,
            ..
        })
    ));
}

#[test]
fn arena_count_sums_every_region() {
    assert_eq!(checked_arena_count([1, 2, 3, 4]).ok(), Some(10));
}

#[test]
fn arena_count_overflow_is_rejected() {
    assert!(matches!(
        checked_arena_count([u64::MAX, 1, 0, 0]).err(),
        Some(OwnedRootBundleError::ArenaCountOverflow)
    ));
}

#[test]
fn preflight_accepts_nonzero_cap_equal_to_workflow_cap() {
    let wf = workflow();
    let cap = u64::from(ResourceContract::DEFAULT.max_slots);
    assert!(preflight(&checkpoint(cap), &wf).is_ok());
}

#[test]
fn preflight_arena_count_boundary_is_the_slot_cap() {
    let wf = workflow();
    let cap = u64::from(ResourceContract::DEFAULT.max_slots);
    let mut at_cap = checkpoint(cap);
    at_cap.symbols = (0..cap).map(|i| format!("s{i}").into_boxed_str()).collect();
    assert!(preflight(&at_cap, &wf).is_ok());
    let mut over = at_cap.clone();
    over.symbols.push(Box::from("extra"));
    assert!(matches!(
        preflight(&over, &wf),
        Err(OwnedRootBundleError::ArenaLimit {
            count: 1_025,
            limit: 1_024,
        })
    ));
}

#[test]
fn preflight_rejects_zero_cap() {
    let wf = workflow();
    assert!(matches!(
        preflight(&checkpoint(0), &wf).err(),
        Some(OwnedRootBundleError::CapMismatch { .. })
    ));
}

#[test]
fn preflight_rejects_cap_differing_from_workflow() {
    let wf = workflow();
    assert!(matches!(
        preflight(&checkpoint(1), &wf).err(),
        Some(OwnedRootBundleError::CapMismatch { .. })
    ));
}
