use super::super::errors::OwnedRootBundleError as Error;
use super::arena;
use crate::errors::CoreResult;
use crate::ids::ObjectId;
use crate::limits::MAX_VALUE_EDGES;
use crate::value_store::{
    ValueStoreCheckpointV1, checked_store_bytes, list_bytes, object_bytes, text_bytes, within,
};

pub(in crate::root_bundle) fn validate(cp: &ValueStoreCheckpointV1) -> Result<(), Error> {
    check_duplicate_keys(cp)?;
    check_edge_work(cp)?;
    store_bytes(cp).map_err(Error::Checkpoint)?;
    Ok(())
}

fn check_duplicate_keys(cp: &ValueStoreCheckpointV1) -> Result<(), Error> {
    let symbol_count = cp.symbols.len();
    let mut markers = arena::reserve(symbol_count, None)?;

    for (obj_idx, fields) in cp.objects.iter().enumerate() {
        let obj_id = ObjectId::new(u32::try_from(obj_idx).map_err(|_| arena::invariant())?);
        check_one_object(&mut markers, obj_id, fields)?;
    }

    Ok(())
}

fn check_one_object(
    markers: &mut [Option<ObjectId>],
    obj_id: ObjectId,
    fields: &[crate::value_store::ObjectField],
) -> Result<(), Error> {
    for field in fields.iter() {
        let key_idx = usize::try_from(field.key.get()).map_err(|_| arena::invariant())?;

        let slot = markers.get_mut(key_idx).ok_or(arena::invariant())?;

        if *slot == Some(obj_id) {
            return Err(Error::GraphDuplicateObjectKey {
                object: obj_id,
                key: field.key,
            });
        }
        *slot = Some(obj_id);
    }
    Ok(())
}

fn check_edge_work(cp: &ValueStoreCheckpointV1) -> Result<u64, Error> {
    let mut total: u64 = 0;

    for list in cp.lists.iter() {
        let len = u64::try_from(list.len()).map_err(|_| arena::invariant())?;
        total = checked_edge_work(total, len)?;
    }

    for fields in cp.objects.iter() {
        let field_count = u64::try_from(fields.len()).map_err(|_| arena::invariant())?;
        let work = field_count
            .checked_mul(2)
            .ok_or(Error::GraphEdgeWorkOverflow)?;
        total = checked_edge_work(total, work)?;
    }

    Ok(total)
}

/// Memory of every entry, measured as the live store measures its inserts.
fn store_bytes(cp: &ValueStoreCheckpointV1) -> CoreResult<u64> {
    let symbols = cp.symbols.iter().map(|text| text_bytes(text.len()));
    let blobs = cp.blobs.iter().map(|blob| text_bytes(blob.len()));
    let lists = cp.lists.iter().map(|list| list_bytes(list.len()));
    let objects = cp.objects.iter().map(|fields| object_bytes(fields.len()));
    symbols
        .chain(blobs)
        .chain(lists)
        .chain(objects)
        .try_fold(0, checked_store_bytes)
}

/// (bytes, edges) of a checkpoint that `validate` accepted.
pub(in crate::root_bundle) fn usage(cp: &ValueStoreCheckpointV1) -> Result<(u64, u64), Error> {
    let bytes = store_bytes(cp).map_err(Error::Checkpoint)?;
    Ok((bytes, check_edge_work(cp)?))
}

pub fn checked_edge_work(current: u64, additional: u64) -> Result<u64, Error> {
    let edges = current
        .checked_add(additional)
        .ok_or(Error::GraphEdgeWorkOverflow)?;
    within(current, additional, MAX_VALUE_EDGES).ok_or(Error::GraphEdgeWorkExceeded {
        edges,
        limit: MAX_VALUE_EDGES,
    })
}
