use super::{
    ArenaNode, BlobId, Counts, Layout, ListId, ObjectId, SymbolId, checked_index, relative,
};

#[test]
fn coordinates_match_flat_enumeration() -> Result<(), Box<dyn std::error::Error>> {
    for symbols in 0..=3 {
        for lists in 0..=3 {
            for objects in 0..=3 {
                for blobs in 0..=3 {
                    let layout = Layout::from_counts(Counts {
                        symbols,
                        lists,
                        objects,
                        blobs,
                    })?;
                    let nodes = (0..symbols)
                        .map(|i| ArenaNode::Symbol(SymbolId::new(i)))
                        .chain((0..lists).map(|i| ArenaNode::List(ListId::new(i))))
                        .chain((0..objects).map(|i| ArenaNode::Object(ObjectId::new(i))))
                        .chain((0..blobs).map(|i| ArenaNode::Blob(BlobId::new(i))));
                    for (index, node) in nodes.enumerate() {
                        check_assert_eq!(layout.index(node)?, index);
                        check_assert_eq!(layout.node(index)?, node);
                    }
                    check_condition!(layout.node(layout.len()).is_err());
                    for past in [
                        ArenaNode::Symbol(SymbolId::new(symbols)),
                        ArenaNode::List(ListId::new(lists)),
                        ArenaNode::Object(ObjectId::new(objects)),
                        ArenaNode::Blob(BlobId::new(blobs)),
                    ] {
                        check_condition!(layout.index(past).is_err());
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn offsets_match_wide_coordinates() -> Result<(), Box<dyn std::error::Error>> {
    for offset in [0, 1, 7, usize::MAX] {
        for index in [0, 1, 7, usize::MAX] {
            let delta = i128::try_from(index)?.saturating_sub(i128::try_from(offset)?);
            check_assert_eq!(relative(index, offset).ok(), usize::try_from(delta).ok());
        }
        for id in [0, 1, 7, u64::MAX.saturating_sub(1), u64::MAX] {
            let wide = u128::try_from(offset)?.saturating_add(u128::from(id));
            let expected = (id != u64::MAX)
                .then(|| usize::try_from(wide).ok())
                .flatten();
            check_assert_eq!(checked_index(offset, id, u64::MAX).ok(), expected);
        }
    }
    Ok(())
}
