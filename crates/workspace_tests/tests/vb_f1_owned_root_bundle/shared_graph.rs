use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_core::ids::{ListId, ObjectId, SlotIdx, SymbolId};
use vb_core::root_bundle::{ArenaNode, OwnedRootBundle, OwnedRootBundleError};
use vb_core::value::{SlotValue, Taint};
use vb_core::value_store::ObjectField;
use vb_core::workflow::{CompiledInputConstraint, CompiledInputSlot, InputSlotKind};

use super::support::{TestResult, checkpoint, fixture};

#[test]
fn shared_cyclic_node_reachable_via_two_roots() -> TestResult<()> {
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
    cp.lists.push(Box::from([SlotValue::List(ListId::new(1))]));
    cp.list_taints.push(Box::from([Taint::Clean]));
    cp.lists.push(Box::from([SlotValue::List(ListId::new(1))]));
    cp.list_taints.push(Box::from([Taint::Clean]));

    let roots: Box<[(SlotIdx, SlotValue, Taint)]> = Box::from([
        (
            SlotIdx::new(0),
            SlotValue::List(ListId::new(0)),
            Taint::Clean,
        ),
        (
            SlotIdx::new(1),
            SlotValue::List(ListId::new(1)),
            Taint::Clean,
        ),
    ]);

    let result = OwnedRootBundle::new(roots, cp, &wf);

    let err = result.err().ok_or("expected cycle error")?;
    match err {
        OwnedRootBundleError::GraphCycle { node } => {
            try_assert_eq!(node, ArenaNode::List(ListId::new(1)))?;
        }
        other => {
            return Err(format!("wrong error variant: {:?}", other).into());
        }
    }

    Ok(())
}

#[test]
fn object_field_taint_propagation() -> TestResult<()> {
    let wf = fixture(
        1,
        vec![CompiledInputSlot {
            slot: SlotIdx::new(0),
            kind: InputSlotKind::Object,
            constraint: CompiledInputConstraint::unconstrained(),
        }],
        8,
        4,
    )?;

    let mut cp = checkpoint(8);
    cp.symbols.push(Box::from("k"));
    cp.objects.push(Box::from([ObjectField::with_taint(
        SymbolId::new(0),
        SlotValue::I64(7),
        Taint::Secret,
    )]));

    let roots_clean: Box<[(SlotIdx, SlotValue, Taint)]> = Box::from([(
        SlotIdx::new(0),
        SlotValue::Object(ObjectId::new(0)),
        Taint::Clean,
    )]);

    let result_clean = OwnedRootBundle::new(roots_clean, cp.clone(), &wf);

    let err = result_clean.err().ok_or("expected taint mismatch error")?;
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
        other => {
            return Err(format!("wrong error variant: {:?}", other).into());
        }
    }

    let roots_secret: Box<[(SlotIdx, SlotValue, Taint)]> = Box::from([(
        SlotIdx::new(0),
        SlotValue::Object(ObjectId::new(0)),
        Taint::Secret,
    )]);

    let bundle = OwnedRootBundle::new(roots_secret.clone(), cp.clone(), &wf)?;

    ensure!(bundle.matches_workflow(&wf))?;
    try_assert_eq!(bundle.roots(), roots_secret.as_ref())?;
    try_assert_eq!(bundle.checkpoint(), &cp)?;
    try_assert_eq!(bundle.input_slots(), wf.input_slots())?;

    Ok(())
}
