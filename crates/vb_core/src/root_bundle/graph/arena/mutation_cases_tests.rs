use super::{Counts, Layout, node_of};
use crate::ids::{BlobId, ListId, ObjectId, SymbolId};
use crate::root_bundle::errors::ArenaNode;
use crate::value::SlotValue;
use crate::value_store::ValueStoreCheckpointV1;

fn layout() -> Option<Layout> {
    Layout::from_counts(Counts {
        symbols: 2,
        lists: 1,
        objects: 1,
        blobs: 1,
    })
    .ok()
}

#[test]
fn layout_length_covers_every_region() -> Result<(), Box<dyn std::error::Error>> {
    check_assert_eq!(layout().ok_or("layout")?.len(), 5);
    Ok(())
}

#[test]
fn node_at_each_region_start_is_decoded() -> Result<(), Box<dyn std::error::Error>> {
    let layout = layout().ok_or("layout")?;
    check_condition!(matches!(layout.node(0).ok(), Some(ArenaNode::Symbol(id)) if id.get() == 0));
    check_condition!(matches!(layout.node(1).ok(), Some(ArenaNode::Symbol(id)) if id.get() == 1));
    check_condition!(matches!(layout.node(2).ok(), Some(ArenaNode::List(id)) if id.get() == 0));
    check_condition!(matches!(layout.node(3).ok(), Some(ArenaNode::Object(id)) if id.get() == 0));
    check_condition!(matches!(layout.node(4).ok(), Some(ArenaNode::Blob(id)) if id.get() == 0));
    Ok(())
}

#[test]
fn index_past_total_is_rejected() -> Result<(), Box<dyn std::error::Error>> {
    check_condition!(layout().ok_or("layout")?.node(5).is_err());
    Ok(())
}

#[test]
fn node_indices_round_trip_and_reject_out_of_range_ids() -> Result<(), Box<dyn std::error::Error>> {
    let layout = layout().ok_or("layout")?;
    check_assert_eq!(
        layout.index(ArenaNode::Symbol(SymbolId::new(0))).ok(),
        Some(0)
    );
    check_assert_eq!(
        layout.index(ArenaNode::Symbol(SymbolId::new(1))).ok(),
        Some(1)
    );
    check_condition!(layout.index(ArenaNode::Symbol(SymbolId::new(2))).is_err());
    check_assert_eq!(layout.index(ArenaNode::List(ListId::new(0))).ok(), Some(2));
    check_condition!(layout.index(ArenaNode::List(ListId::new(1))).is_err());
    check_assert_eq!(
        layout.index(ArenaNode::Object(ObjectId::new(0))).ok(),
        Some(3)
    );
    check_condition!(layout.index(ArenaNode::Object(ObjectId::new(1))).is_err());
    check_assert_eq!(layout.index(ArenaNode::Blob(BlobId::new(0))).ok(), Some(4));
    check_condition!(layout.index(ArenaNode::Blob(BlobId::new(1))).is_err());
    Ok(())
}

#[test]
fn node_of_maps_only_reference_values() {
    assert!(matches!(
        node_of(SlotValue::Symbol(SymbolId::new(3))),
        Some(ArenaNode::Symbol(id)) if id.get() == 3
    ));
    assert!(node_of(SlotValue::Null).is_none());
    assert!(node_of(SlotValue::I64(4)).is_none());
}

#[test]
fn layout_from_checkpoint_counts_each_region() -> Result<(), Box<dyn std::error::Error>> {
    let checkpoint = ValueStoreCheckpointV1 {
        symbols: vec![Box::from("a"), Box::from("b")],
        lists: vec![Box::default()],
        list_taints: vec![Box::default()],
        objects: Vec::new(),
        blobs: vec![bytes::Bytes::from_static(b"x")],
        max_arena_entries: 0,
    };
    let layout = Layout::new(&checkpoint).ok().ok_or("layout")?;
    check_assert_eq!(layout.len(), 4);
    check_condition!(matches!(layout.node(3).ok(), Some(ArenaNode::Blob(id)) if id.get() == 0));
    Ok(())
}
