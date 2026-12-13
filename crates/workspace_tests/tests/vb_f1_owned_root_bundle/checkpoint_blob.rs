use bytes::Bytes;
use vb_core::errors::CoreError;
use vb_core::ids::{BlobId, SlotIdx};
use vb_core::root_bundle::{OwnedRootBundle, OwnedRootBundleError};
use vb_core::value::{SlotValue, Taint};
use vb_core::workflow::{CompiledInputConstraint, CompiledInputSlot, InputSlotKind};

use super::support::{TestResult, checkpoint, fixture};

#[test]
fn list_taint_count_mismatch() -> TestResult<()> {
    let inputs = vec![CompiledInputSlot {
        slot: SlotIdx::new(0),
        kind: InputSlotKind::I64,
        constraint: CompiledInputConstraint::unconstrained(),
    }];
    let wf = fixture(1, inputs, 8, 4)?;

    let mut cp = checkpoint(8);
    cp.lists.push(Box::from([SlotValue::Null]));

    let roots: Box<[(SlotIdx, SlotValue, Taint)]> =
        Box::from([(SlotIdx::new(0), SlotValue::I64(42), Taint::Clean)]);
    let result = OwnedRootBundle::new(roots, cp, &wf);

    let err = result.err().ok_or("expected error")?;
    match err {
        OwnedRootBundleError::Checkpoint(CoreError::InternalInvariantViolation { reason }) => {
            if reason.as_str() != "list_taint_count_mismatch" {
                return Err(format!("wrong reason: {reason}").into());
            }
        }
        other => return Err(format!("wrong error: {other:?}").into()),
    }
    Ok(())
}

#[test]
fn blob_limit_enforced() -> TestResult<()> {
    let inputs = vec![CompiledInputSlot {
        slot: SlotIdx::new(0),
        kind: InputSlotKind::I64,
        constraint: CompiledInputConstraint::unconstrained(),
    }];
    let wf = fixture(1, inputs, 8, 4)?;

    let mut cp = checkpoint(8);
    cp.blobs.push(Bytes::from_static(b"12345"));

    let roots: Box<[(SlotIdx, SlotValue, Taint)]> =
        Box::from([(SlotIdx::new(0), SlotValue::I64(42), Taint::Clean)]);
    let result = OwnedRootBundle::new(roots, cp, &wf);

    let err = result.err().ok_or("expected error")?;
    match err {
        OwnedRootBundleError::BlobLimit { blob, len, limit } => {
            if blob != BlobId::new(0_u64) || len != 5 || limit != 4 {
                return Err(format!("wrong blob limit fields: {blob:?} {len} {limit}").into());
            }
        }
        other => return Err(format!("wrong error: {other:?}").into()),
    }
    Ok(())
}

#[test]
fn exact_bound_blob_success() -> TestResult<()> {
    let inputs = vec![CompiledInputSlot {
        slot: SlotIdx::new(0),
        kind: InputSlotKind::Blob,
        constraint: CompiledInputConstraint::unconstrained(),
    }];
    let wf = fixture(1, inputs.clone(), 8, 4)?;

    let mut cp = checkpoint(8);
    cp.blobs.push(Bytes::from_static(b"1234"));
    let saved_cp = cp.clone();

    let roots: Box<[(SlotIdx, SlotValue, Taint)]> = Box::from([(
        SlotIdx::new(0),
        SlotValue::Blob(BlobId::new(0_u64)),
        Taint::Clean,
    )]);
    let bundle = OwnedRootBundle::new(roots, cp, &wf)?;

    let expected_roots: Box<[(SlotIdx, SlotValue, Taint)]> = Box::from([(
        SlotIdx::new(0),
        SlotValue::Blob(BlobId::new(0_u64)),
        Taint::Clean,
    )]);
    if bundle.roots() != expected_roots.as_ref() {
        return Err("roots mismatch".into());
    }

    if bundle.checkpoint() != &saved_cp {
        return Err("checkpoint mismatch".into());
    }

    if !bundle.matches_workflow(&wf) {
        return Err("workflow mismatch".into());
    }

    Ok(())
}
