use velvet_ballistics_workspace_tests::try_assert_eq;

use super::support::{TestResult, checkpoint, fixture};
use vb_core::ids::SlotIdx;
use vb_core::root_bundle::{OwnedRootBundle, OwnedRootBundleError};
use vb_core::value::{SlotValue, Taint};
use vb_core::workflow::{CompiledInputConstraint, CompiledInputSlot, InputSlotKind};

#[test]
fn out_of_range_before_duplicate_and_missing() -> TestResult<()> {
    let wf = fixture(
        3,
        vec![
            CompiledInputSlot {
                slot: SlotIdx::new(0),
                kind: InputSlotKind::I64,
                constraint: CompiledInputConstraint::unconstrained(),
            },
            CompiledInputSlot {
                slot: SlotIdx::new(2),
                kind: InputSlotKind::I64,
                constraint: CompiledInputConstraint::unconstrained(),
            },
        ],
        8,
        4,
    )?;
    let cp = checkpoint(8);
    let roots = Box::from([
        (SlotIdx::new(0), SlotValue::I64(1), Taint::Clean),
        (SlotIdx::new(0), SlotValue::I64(2), Taint::Clean),
        (SlotIdx::new(3), SlotValue::I64(3), Taint::Clean),
    ]);

    let err = OwnedRootBundle::new(roots, cp, &wf)
        .err()
        .ok_or("expected error")?;

    match err {
        OwnedRootBundleError::RootSlotOutOfRange { slot, max } => {
            try_assert_eq!(slot, SlotIdx::new(3))?;
            try_assert_eq!(max, 3_u16)?;
        }
        other => return Err(format!("wrong error: {other:?}").into()),
    }
    Ok(())
}

#[test]
fn duplicate_before_extra_and_missing() -> TestResult<()> {
    let wf = fixture(
        3,
        vec![
            CompiledInputSlot {
                slot: SlotIdx::new(0),
                kind: InputSlotKind::I64,
                constraint: CompiledInputConstraint::unconstrained(),
            },
            CompiledInputSlot {
                slot: SlotIdx::new(2),
                kind: InputSlotKind::I64,
                constraint: CompiledInputConstraint::unconstrained(),
            },
        ],
        8,
        4,
    )?;
    let cp = checkpoint(8);
    let roots = Box::from([
        (SlotIdx::new(1), SlotValue::I64(1), Taint::Clean),
        (SlotIdx::new(1), SlotValue::I64(2), Taint::Clean),
        (SlotIdx::new(0), SlotValue::I64(3), Taint::Clean),
    ]);

    let err = OwnedRootBundle::new(roots, cp, &wf)
        .err()
        .ok_or("expected error")?;

    match err {
        OwnedRootBundleError::RootSlotDuplicate { slot } => {
            try_assert_eq!(slot, SlotIdx::new(1))?;
        }
        other => return Err(format!("wrong error: {other:?}").into()),
    }
    Ok(())
}

#[test]
fn extra_before_missing() -> TestResult<()> {
    let wf = fixture(
        3,
        vec![
            CompiledInputSlot {
                slot: SlotIdx::new(0),
                kind: InputSlotKind::I64,
                constraint: CompiledInputConstraint::unconstrained(),
            },
            CompiledInputSlot {
                slot: SlotIdx::new(2),
                kind: InputSlotKind::I64,
                constraint: CompiledInputConstraint::unconstrained(),
            },
        ],
        8,
        4,
    )?;
    let cp = checkpoint(8);
    let roots = Box::from([
        (SlotIdx::new(1), SlotValue::I64(1), Taint::Clean),
        (SlotIdx::new(0), SlotValue::I64(2), Taint::Clean),
    ]);

    let err = OwnedRootBundle::new(roots, cp, &wf)
        .err()
        .ok_or("expected error")?;

    match err {
        OwnedRootBundleError::RootSlotExtra { slot } => {
            try_assert_eq!(slot, SlotIdx::new(1))?;
        }
        other => return Err(format!("wrong error: {other:?}").into()),
    }
    Ok(())
}

#[test]
fn missing_slot_detected() -> TestResult<()> {
    let wf = fixture(
        3,
        vec![
            CompiledInputSlot {
                slot: SlotIdx::new(0),
                kind: InputSlotKind::I64,
                constraint: CompiledInputConstraint::required(),
            },
            CompiledInputSlot {
                slot: SlotIdx::new(2),
                kind: InputSlotKind::I64,
                constraint: CompiledInputConstraint::required(),
            },
        ],
        8,
        4,
    )?;
    let cp = checkpoint(8);
    let roots = Box::from([]);

    let err = OwnedRootBundle::new(roots, cp, &wf)
        .err()
        .ok_or("expected error")?;

    match err {
        OwnedRootBundleError::RootSlotMissing { slot } => {
            try_assert_eq!(slot, SlotIdx::new(0))?;
        }
        other => return Err(format!("wrong error: {other:?}").into()),
    }
    Ok(())
}
