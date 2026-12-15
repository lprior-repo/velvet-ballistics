use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use bytes::Bytes;
use vb_core::ids::{BlobId, ListId, ObjectId, SlotIdx, SymbolId};
use vb_core::root_bundle::{ArenaNode, OwnedRootBundle, OwnedRootBundleError};
use vb_core::value::{SlotValue, Taint};
use vb_core::value_store::ObjectField;
use vb_core::workflow::{CompiledInputConstraint, CompiledInputSlot, InputSlotKind};

use super::support::{TestResult, checkpoint, fixture};

#[test]
fn object_keys_are_reachable() -> TestResult<()> {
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
    cp.symbols.push(Box::from("left"));
    cp.symbols.push(Box::from("right"));
    cp.objects.push(Box::from([
        ObjectField::clean(SymbolId::new(0), SlotValue::I64(1)),
        ObjectField::clean(SymbolId::new(1), SlotValue::I64(2)),
    ]));

    let roots: Box<[(SlotIdx, SlotValue, Taint)]> = Box::from([(
        SlotIdx::new(0),
        SlotValue::Object(ObjectId::new(0)),
        Taint::Clean,
    )]);

    let bundle = OwnedRootBundle::new(roots.clone(), cp.clone(), &wf)?;

    ensure!(bundle.matches_workflow(&wf))?;
    try_assert_eq!(bundle.roots(), roots.as_ref())?;
    try_assert_eq!(bundle.checkpoint(), &cp)?;
    ensure!(bundle.has_root(SlotIdx::new(0)))?;

    match bundle.root(SlotIdx::new(0)) {
        Some((value, taint)) => {
            try_assert_eq!(value, SlotValue::Object(ObjectId::new(0)))?;
            try_assert_eq!(taint, Taint::Clean)?;
        }
        None => return Err("root should be Some".into()),
    }

    Ok(())
}

#[test]
fn duplicate_object_key() -> TestResult<()> {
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
    cp.symbols.push(Box::from("key"));
    cp.objects.push(Box::from([
        ObjectField::clean(SymbolId::new(0), SlotValue::I64(1)),
        ObjectField::clean(SymbolId::new(0), SlotValue::I64(2)),
    ]));

    let roots: Box<[(SlotIdx, SlotValue, Taint)]> = Box::from([(
        SlotIdx::new(0),
        SlotValue::Object(ObjectId::new(0)),
        Taint::Clean,
    )]);

    let result = OwnedRootBundle::new(roots, cp, &wf);

    let err = result.err().ok_or("expected duplicate key error")?;
    match err {
        OwnedRootBundleError::GraphDuplicateObjectKey { object, key } => {
            try_assert_eq!(object, ObjectId::new(0))?;
            try_assert_eq!(key, SymbolId::new(0))?;
        }
        other => {
            return Err(format!("wrong error variant: {:?}", other).into());
        }
    }

    Ok(())
}

#[test]
fn every_arena_unreachable() -> TestResult<()> {
    let cases = [
        ArenaNode::Symbol(SymbolId::new(0)),
        ArenaNode::List(ListId::new(0)),
        ArenaNode::Object(ObjectId::new(0)),
        ArenaNode::Blob(BlobId::new(0)),
    ];

    let mut checked = 0_u64;

    for node in cases {
        checked = checked.checked_add(1).ok_or("count overflow")?;

        let wf = fixture(
            1,
            vec![CompiledInputSlot {
                slot: SlotIdx::new(0),
                kind: InputSlotKind::I64,
                constraint: CompiledInputConstraint::unconstrained(),
            }],
            8,
            4,
        )?;

        let mut cp = checkpoint(8);
        match &node {
            ArenaNode::Symbol(_) => {
                cp.symbols.push(Box::from("s"));
            }
            ArenaNode::List(_) => {
                cp.lists.push(Box::from([]));
                cp.list_taints.push(Box::from([]));
            }
            ArenaNode::Object(_) => {
                cp.objects.push(Box::from([]));
            }
            ArenaNode::Blob(_) => {
                cp.blobs.push(Bytes::from_static(b"x"));
            }
        }

        let roots: Box<[(SlotIdx, SlotValue, Taint)]> =
            Box::from([(SlotIdx::new(0), SlotValue::I64(1), Taint::Clean)]);

        let result = OwnedRootBundle::new(roots, cp, &wf);

        let err = result.err().ok_or("expected unreachable error")?;
        match err {
            OwnedRootBundleError::GraphUnreachable { node: actual } => {
                try_assert_eq!(actual, node)?;
            }
            other => {
                return Err(format!("wrong error variant: {:?}", other).into());
            }
        }
    }

    try_assert_eq!(checked, 4)?;
    Ok(())
}
