use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_core::ids::{ListId, SlotIdx};
use vb_core::root_bundle::OwnedRootBundle;
use vb_core::value::{SlotValue, Taint};
use vb_core::workflow::{
    CompiledInputConstraint, CompiledInputSlot, CompiledWorkflow, InputSlotKind,
};

use super::support::{TestResult, checkpoint, fixture};

#[test]
fn scalar_i64_root_clean_exact_retention() -> TestResult<()> {
    let wf = fixture(
        1,
        vec![CompiledInputSlot {
            slot: SlotIdx::new(0),
            kind: InputSlotKind::I64,
            constraint: CompiledInputConstraint::unconstrained(),
        }],
        1,
        1024,
    )?;
    let cp = checkpoint(1);
    let roots: Box<[(SlotIdx, SlotValue, Taint)]> =
        Box::from([(SlotIdx::new(0), SlotValue::I64(42), Taint::Clean)]);

    let bundle = OwnedRootBundle::new(roots.clone(), cp.clone(), &wf)?;

    try_assert_eq!(bundle.digest(), wf.digest())?;
    try_assert_eq!(bundle.frame_slot_count(), 1)?;
    try_assert_eq!(bundle.input_slots(), wf.input_slots())?;
    try_assert_eq!(bundle.resource_contract(), &wf.resource_contract())?;
    try_assert_eq!(bundle.input_slot_count(), 1)?;
    try_assert_eq!(bundle.roots(), roots.as_ref())?;
    try_assert_eq!(bundle.checkpoint(), &cp)?;
    ensure!(bundle.has_root(SlotIdx::new(0)))?;
    ensure!(!bundle.has_root(SlotIdx::new(1)))?;
    match bundle.root(SlotIdx::new(0)) {
        Some((value, taint)) => {
            try_assert_eq!(value, SlotValue::I64(42))?;
            try_assert_eq!(taint, Taint::Clean)?;
        }
        None => return Err("root should be Some".into()),
    }
    ensure!(bundle.matches_workflow(&wf))?;
    Ok(())
}

#[test]
fn scalar_list_mixed_roots_valid() -> TestResult<()> {
    let wf = fixture(
        2,
        vec![
            CompiledInputSlot {
                slot: SlotIdx::new(0),
                kind: InputSlotKind::I64,
                constraint: CompiledInputConstraint::unconstrained(),
            },
            CompiledInputSlot {
                slot: SlotIdx::new(1),
                kind: InputSlotKind::List,
                constraint: CompiledInputConstraint::unconstrained(),
            },
        ],
        4,
        1024,
    )?;
    let mut cp = checkpoint(4);
    cp.lists.push(Box::from([SlotValue::I64(99)]));
    cp.list_taints.push(Box::from([Taint::Clean]));
    let roots: Box<[(SlotIdx, SlotValue, Taint)]> = Box::from([
        (SlotIdx::new(0), SlotValue::I64(42), Taint::Clean),
        (
            SlotIdx::new(1),
            SlotValue::List(ListId::new(0)),
            Taint::Clean,
        ),
    ]);

    let bundle = OwnedRootBundle::new(roots.clone(), cp.clone(), &wf)?;

    try_assert_eq!(bundle.input_slot_count(), 2)?;
    try_assert_eq!(bundle.roots(), roots.as_ref())?;
    try_assert_eq!(bundle.checkpoint(), &cp)?;
    ensure!(bundle.has_root(SlotIdx::new(0)))?;
    ensure!(bundle.has_root(SlotIdx::new(1)))?;
    match bundle.root(SlotIdx::new(0)) {
        Some((value, taint)) => {
            try_assert_eq!(value, SlotValue::I64(42))?;
            try_assert_eq!(taint, Taint::Clean)?;
        }
        None => return Err("root 0 should be Some".into()),
    }
    match bundle.root(SlotIdx::new(1)) {
        Some((value, taint)) => {
            try_assert_eq!(value, SlotValue::List(ListId::new(0)))?;
            try_assert_eq!(taint, Taint::Clean)?;
        }
        None => return Err("root 1 should be Some".into()),
    }
    try_assert_eq!(bundle.checkpoint().lists.len(), 1)?;
    try_assert_eq!(bundle.checkpoint().list_taints.len(), 1)?;
    ensure!(bundle.matches_workflow(&wf))?;
    Ok(())
}

#[test]
fn unsorted_root_permutations_same_bundle() -> TestResult<()> {
    let wf = fixture(
        2,
        vec![
            CompiledInputSlot {
                slot: SlotIdx::new(0),
                kind: InputSlotKind::I64,
                constraint: CompiledInputConstraint::unconstrained(),
            },
            CompiledInputSlot {
                slot: SlotIdx::new(1),
                kind: InputSlotKind::I64,
                constraint: CompiledInputConstraint::unconstrained(),
            },
        ],
        2,
        1024,
    )?;
    let cp1 = checkpoint(2);
    let cp2 = checkpoint(2);
    let roots_a: Box<[(SlotIdx, SlotValue, Taint)]> = Box::from([
        (SlotIdx::new(0), SlotValue::I64(10), Taint::Clean),
        (SlotIdx::new(1), SlotValue::I64(20), Taint::Clean),
    ]);
    let roots_b: Box<[(SlotIdx, SlotValue, Taint)]> = Box::from([
        (SlotIdx::new(1), SlotValue::I64(20), Taint::Clean),
        (SlotIdx::new(0), SlotValue::I64(10), Taint::Clean),
    ]);

    let bundle_a = OwnedRootBundle::new(roots_a.clone(), cp1.clone(), &wf)?;
    let bundle_b = OwnedRootBundle::new(roots_b.clone(), cp2.clone(), &wf)?;

    let expected: Box<[(SlotIdx, SlotValue, Taint)]> = Box::from([
        (SlotIdx::new(0), SlotValue::I64(10), Taint::Clean),
        (SlotIdx::new(1), SlotValue::I64(20), Taint::Clean),
    ]);
    try_assert_eq!(bundle_a.roots(), expected.as_ref())?;
    try_assert_eq!(bundle_b.roots(), expected.as_ref())?;
    try_assert_eq!(bundle_a.input_slots(), bundle_b.input_slots())?;
    try_assert_eq!(bundle_a.resource_contract(), bundle_b.resource_contract())?;
    try_assert_eq!(bundle_a.checkpoint(), bundle_b.checkpoint())?;
    try_assert_eq!(bundle_a.input_slot_count(), 2)?;
    try_assert_eq!(bundle_b.input_slot_count(), 2)?;
    ensure!(bundle_a.has_root(SlotIdx::new(0)))?;
    ensure!(bundle_a.has_root(SlotIdx::new(1)))?;
    ensure!(bundle_b.has_root(SlotIdx::new(0)))?;
    ensure!(bundle_b.has_root(SlotIdx::new(1)))?;
    Ok(())
}

#[test]
fn different_resource_contract_fails_matches() -> TestResult<()> {
    let wf = fixture(
        1,
        vec![CompiledInputSlot {
            slot: SlotIdx::new(0),
            kind: InputSlotKind::I64,
            constraint: CompiledInputConstraint::unconstrained(),
        }],
        1,
        1024,
    )?;
    let cp = checkpoint(1);
    let roots: Box<[(SlotIdx, SlotValue, Taint)]> =
        Box::from([(SlotIdx::new(0), SlotValue::I64(42), Taint::Clean)]);
    let bundle = OwnedRootBundle::new(roots.clone(), cp.clone(), &wf)?;

    let mut parts = wf.to_parts();
    parts.resource_contract.max_slots = 2;
    let wf2 = CompiledWorkflow::try_from_parts(parts)?;

    try_assert_eq!(wf.digest(), wf2.digest())?;
    ensure!(!bundle.matches_workflow(&wf2))?;
    Ok(())
}
