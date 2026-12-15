use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_core::ids::{ListId, SlotIdx};
use vb_core::root_bundle::{OwnedRootBundle, OwnedRootBundleError};
use vb_core::value::{SlotValue, Taint};
use vb_core::workflow::{CompiledInputConstraint, CompiledInputSlot, InputSlotKind};

use super::support::{TestResult, checkpoint, fixture};

#[test]
fn alias_root_independence() -> TestResult<()> {
    let wf = fixture(
        2,
        vec![
            CompiledInputSlot {
                slot: SlotIdx::new(0),
                kind: InputSlotKind::List,
                constraint: CompiledInputConstraint::unconstrained(),
            },
            CompiledInputSlot {
                slot: SlotIdx::new(1),
                kind: InputSlotKind::List,
                constraint: CompiledInputConstraint::unconstrained(),
            },
        ],
        8,
        4,
    )?;
    let mut cp = checkpoint(8);
    cp.lists.push(Box::from([SlotValue::I64(1)]));
    cp.list_taints.push(Box::from([Taint::Secret]));
    let roots: Box<[(SlotIdx, SlotValue, Taint)]> = Box::from([
        (
            SlotIdx::new(0),
            SlotValue::List(ListId::new(0)),
            Taint::TimeDependent,
        ),
        (
            SlotIdx::new(1),
            SlotValue::List(ListId::new(0)),
            Taint::Clean,
        ),
    ]);

    let err = OwnedRootBundle::new(roots, cp, &wf)
        .err()
        .ok_or("expected taint mismatch")?;

    match err {
        OwnedRootBundleError::TaintMismatch {
            slot,
            expected,
            actual,
        } => {
            try_assert_eq!(slot, SlotIdx::new(1))?;
            try_assert_eq!(expected, Taint::Secret)?;
            try_assert_eq!(actual, Taint::Clean)?;
        }
        other => return Err(format!("expected TaintMismatch, got {:?}", other).into()),
    }
    Ok(())
}

#[test]
fn transitive_propagation() -> TestResult<()> {
    let wf = fixture(
        1,
        vec![CompiledInputSlot {
            slot: SlotIdx::new(0),
            kind: InputSlotKind::List,
            constraint: CompiledInputConstraint::unconstrained(),
        }],
        8,
        4,
    )?;
    let mut cp = checkpoint(8);
    cp.lists.push(Box::from([SlotValue::List(ListId::new(1))]));
    cp.lists.push(Box::from([SlotValue::I64(1)]));
    cp.list_taints.push(Box::from([Taint::Clean]));
    cp.list_taints.push(Box::from([Taint::Secret]));

    let roots_clean: Box<[(SlotIdx, SlotValue, Taint)]> = Box::from([(
        SlotIdx::new(0),
        SlotValue::List(ListId::new(0)),
        Taint::Clean,
    )]);
    let err = OwnedRootBundle::new(roots_clean, cp.clone(), &wf)
        .err()
        .ok_or("expected taint mismatch")?;
    match err {
        OwnedRootBundleError::TaintMismatch {
            slot,
            expected,
            actual,
        } => {
            try_assert_eq!(slot, SlotIdx::new(0))?;
            try_assert_eq!(expected, Taint::Secret)?;
            try_assert_eq!(actual, Taint::Clean)?;
        }
        other => return Err(format!("expected TaintMismatch, got {:?}", other).into()),
    }

    let roots_secret: Box<[(SlotIdx, SlotValue, Taint)]> = Box::from([(
        SlotIdx::new(0),
        SlotValue::List(ListId::new(0)),
        Taint::Secret,
    )]);
    let bundle = OwnedRootBundle::new(roots_secret.clone(), cp.clone(), &wf)?;
    try_assert_eq!(bundle.roots(), roots_secret.as_ref())?;
    try_assert_eq!(bundle.checkpoint(), &cp)?;
    try_assert_eq!(bundle.input_slot_count(), 1)?;
    ensure!(bundle.has_root(SlotIdx::new(0)))?;
    match bundle.root(SlotIdx::new(0)) {
        Some((value, taint)) => {
            try_assert_eq!(value, SlotValue::List(ListId::new(0)))?;
            try_assert_eq!(taint, Taint::Secret)?;
        }
        None => return Err("root should be Some".into()),
    }
    try_assert_eq!(bundle.checkpoint().lists.len(), 2)?;
    try_assert_eq!(bundle.checkpoint().list_taints.len(), 2)?;
    ensure!(bundle.matches_workflow(&wf))?;
    Ok(())
}
