use crate::ids::{ListId, SlotIdx, SymbolId};
use crate::root_bundle::errors::{ArenaNode, OwnedRootBundleError};
use crate::value::{SlotValue, Taint};
use crate::value_store::ValueStoreCheckpointV1;

type Roots = Vec<(SlotIdx, SlotValue, Taint)>;

fn checkpoint(
    symbols: Vec<Box<str>>,
    lists: Vec<Box<[SlotValue]>>,
    list_taints: Vec<Box<[Taint]>>,
) -> ValueStoreCheckpointV1 {
    ValueStoreCheckpointV1 {
        symbols,
        lists,
        list_taints,
        objects: Vec::new(),
        blobs: Vec::new(),
        max_arena_entries: 0,
    }
}

fn chain(lists: u32) -> ValueStoreCheckpointV1 {
    let last = lists.saturating_sub(1);
    let values = (0..lists)
        .map(|i| {
            if i < last {
                vec![SlotValue::List(ListId::new(i.saturating_add(1)))].into_boxed_slice()
            } else {
                Box::default()
            }
        })
        .collect();
    let taints = (0..lists)
        .map(|i| {
            if i < last {
                vec![Taint::Clean].into_boxed_slice()
            } else {
                Box::default()
            }
        })
        .collect();
    checkpoint(Vec::new(), values, taints)
}

fn root_list(list: u32) -> Roots {
    vec![(
        SlotIdx::new(0),
        SlotValue::List(ListId::new(list)),
        Taint::Clean,
    )]
}

fn validate(cp: &ValueStoreCheckpointV1, roots: &Roots) -> Option<OwnedRootBundleError> {
    crate::root_bundle::graph::validate(cp, roots, 0).err()
}

#[test]
fn chain_of_64_lists_is_within_depth_limit() {
    assert!(validate(&chain(64), &root_list(0)).is_none());
}

#[test]
fn chain_of_65_lists_exceeds_depth_limit() {
    assert!(matches!(
        validate(&chain(65), &root_list(0)),
        Some(OwnedRootBundleError::GraphDepth { depth: 65, .. })
    ));
}

#[test]
fn self_containing_list_is_a_cycle() {
    let cp = checkpoint(
        Vec::new(),
        vec![vec![SlotValue::List(ListId::new(0))].into_boxed_slice()],
        vec![vec![Taint::Clean].into_boxed_slice()],
    );
    assert!(matches!(
        validate(&cp, &root_list(0)),
        Some(OwnedRootBundleError::GraphCycle { .. })
    ));
}

#[test]
fn shared_completed_child_is_accepted() {
    let cp = checkpoint(
        vec![Box::from("a")],
        vec![
            vec![
                SlotValue::List(ListId::new(1)),
                SlotValue::List(ListId::new(1)),
            ]
            .into_boxed_slice(),
            vec![SlotValue::Symbol(SymbolId::new(0))].into_boxed_slice(),
        ],
        vec![
            vec![Taint::Clean, Taint::Clean].into_boxed_slice(),
            vec![Taint::Clean].into_boxed_slice(),
        ],
    );
    assert!(validate(&cp, &root_list(0)).is_none());
}

#[test]
fn unreachable_symbol_is_rejected() {
    let cp = checkpoint(vec![Box::from("a")], Vec::new(), Vec::new());
    assert!(matches!(
        validate(&cp, &Vec::new()),
        Some(OwnedRootBundleError::GraphUnreachable {
            node: ArenaNode::Symbol(id)
        }) if id == SymbolId::new(0)
    ));
}
