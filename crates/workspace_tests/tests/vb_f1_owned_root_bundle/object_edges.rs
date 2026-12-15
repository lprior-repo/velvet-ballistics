use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_core::ids::{ListId, ObjectId, SlotIdx, SymbolId};
use vb_core::root_bundle::{ArenaNode, OwnedRootBundle, OwnedRootBundleError};
use vb_core::value::{SlotValue, Taint};
use vb_core::value_store::ObjectField;
use vb_core::workflow::{CompiledInputConstraint, CompiledInputSlot, InputSlotKind};

use super::support::{TestResult, checkpoint, fixture};

#[test]
fn key_reuse_across_objects_accepted() -> TestResult<()> {
    let wf = fixture(
        2,
        vec![
            CompiledInputSlot {
                slot: SlotIdx::new(0),
                kind: InputSlotKind::Object,
                constraint: CompiledInputConstraint::unconstrained(),
            },
            CompiledInputSlot {
                slot: SlotIdx::new(1),
                kind: InputSlotKind::Object,
                constraint: CompiledInputConstraint::unconstrained(),
            },
        ],
        8,
        4,
    )?;

    let mut cp = checkpoint(8);
    cp.symbols.push(Box::from("key"));
    cp.objects.push(Box::from([ObjectField::clean(
        SymbolId::new(0),
        SlotValue::I64(1),
    )]));
    cp.objects.push(Box::from([ObjectField::clean(
        SymbolId::new(0),
        SlotValue::I64(2),
    )]));

    let roots: Box<[(SlotIdx, SlotValue, Taint)]> = Box::from([
        (
            SlotIdx::new(0),
            SlotValue::Object(ObjectId::new(0)),
            Taint::Clean,
        ),
        (
            SlotIdx::new(1),
            SlotValue::Object(ObjectId::new(1)),
            Taint::Clean,
        ),
    ]);

    let bundle = OwnedRootBundle::new(roots.clone(), cp.clone(), &wf)?;

    ensure!(bundle.matches_workflow(&wf))?;
    try_assert_eq!(bundle.roots(), roots.as_ref())?;
    try_assert_eq!(bundle.checkpoint(), &cp)?;
    ensure!(bundle.has_root(SlotIdx::new(0)))?;
    ensure!(bundle.has_root(SlotIdx::new(1)))?;

    match bundle.root(SlotIdx::new(0)) {
        Some((value, taint)) => {
            try_assert_eq!(value, SlotValue::Object(ObjectId::new(0)))?;
            try_assert_eq!(taint, Taint::Clean)?;
        }
        None => return Err("root 0 should be Some".into()),
    }

    match bundle.root(SlotIdx::new(1)) {
        Some((value, taint)) => {
            try_assert_eq!(value, SlotValue::Object(ObjectId::new(1)))?;
            try_assert_eq!(taint, Taint::Clean)?;
        }
        None => return Err("root 1 should be Some".into()),
    }

    Ok(())
}

#[test]
fn indirect_mixed_cycle_rejected() -> TestResult<()> {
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
    cp.symbols.push(Box::from("key"));
    cp.lists
        .push(Box::from([SlotValue::Object(ObjectId::new(0))]));
    cp.list_taints.push(Box::from([Taint::Clean]));
    cp.objects.push(Box::from([ObjectField::clean(
        SymbolId::new(0),
        SlotValue::List(ListId::new(0)),
    )]));

    let roots: Box<[(SlotIdx, SlotValue, Taint)]> = Box::from([(
        SlotIdx::new(0),
        SlotValue::List(ListId::new(0)),
        Taint::Clean,
    )]);

    let result = OwnedRootBundle::new(roots, cp, &wf);

    let err = result.err().ok_or("expected cycle error")?;
    match err {
        OwnedRootBundleError::GraphCycle { node } => {
            try_assert_eq!(node, ArenaNode::List(ListId::new(0)))?;
        }
        other => {
            return Err(format!("wrong error variant: {:?}", other).into());
        }
    }

    Ok(())
}
