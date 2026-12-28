use crate::errors::CoreError;
use crate::ids::{BlobId, ListId, ObjectId, SymbolId};
use crate::root_bundle::errors::{ArenaNode, OwnedRootBundleError};
use crate::value::SlotValue;
use crate::value_store::ValueStoreCheckpointV1;

#[cfg(test)]
mod mutation_cases_tests;

pub(in crate::root_bundle) struct Layout {
    symbol_count: u32,
    list_count: u32,
    object_count: u32,
    blob_count: u64,
    list_offset: usize,
    object_offset: usize,
    blob_offset: usize,
    total: usize,
}

struct Counts {
    symbols: u32,
    lists: u32,
    objects: u32,
    blobs: u64,
}

struct Offsets {
    list: usize,
    object: usize,
    blob: usize,
    total: usize,
}

impl Layout {
    pub(in crate::root_bundle) fn new(
        checkpoint: &ValueStoreCheckpointV1,
    ) -> Result<Self, OwnedRootBundleError> {
        let counts = convert_counts(checkpoint)?;
        Self::from_counts(counts)
    }

    fn from_counts(counts: Counts) -> Result<Self, OwnedRootBundleError> {
        let offsets = compute_offsets(&counts)?;
        Ok(Self {
            symbol_count: counts.symbols,
            list_count: counts.lists,
            object_count: counts.objects,
            blob_count: counts.blobs,
            list_offset: offsets.list,
            object_offset: offsets.object,
            blob_offset: offsets.blob,
            total: offsets.total,
        })
    }

    pub(in crate::root_bundle) fn len(&self) -> usize {
        self.total
    }

    pub(in crate::root_bundle) fn index(
        &self,
        node: ArenaNode,
    ) -> Result<usize, OwnedRootBundleError> {
        match node {
            ArenaNode::Symbol(id) => at(0, id.get(), self.symbol_count),
            ArenaNode::List(id) => at(self.list_offset, id.get(), self.list_count),
            ArenaNode::Object(id) => at(self.object_offset, id.get(), self.object_count),
            ArenaNode::Blob(id) => checked_index(self.blob_offset, id.get(), self.blob_count),
        }
    }

    pub(in crate::root_bundle) fn node(
        &self,
        index: usize,
    ) -> Result<ArenaNode, OwnedRootBundleError> {
        node_from_index(self, index)
    }
}

fn convert_counts(checkpoint: &ValueStoreCheckpointV1) -> Result<Counts, OwnedRootBundleError> {
    let symbols = u32::try_from(checkpoint.symbols.len()).map_err(|_| invariant())?;
    let lists = u32::try_from(checkpoint.lists.len()).map_err(|_| invariant())?;
    let objects = u32::try_from(checkpoint.objects.len()).map_err(|_| invariant())?;
    let blobs = u64::try_from(checkpoint.blobs.len()).map_err(|_| invariant())?;
    Ok(Counts {
        symbols,
        lists,
        objects,
        blobs,
    })
}

fn compute_offsets(counts: &Counts) -> Result<Offsets, OwnedRootBundleError> {
    let list = usize::try_from(counts.symbols).map_err(|_| invariant())?;
    let list_count = usize::try_from(counts.lists).map_err(|_| invariant())?;
    let object = list
        .checked_add(list_count)
        .ok_or(OwnedRootBundleError::ArenaCountOverflow)?;
    let object_count = usize::try_from(counts.objects).map_err(|_| invariant())?;
    let blob = object
        .checked_add(object_count)
        .ok_or(OwnedRootBundleError::ArenaCountOverflow)?;
    let blob_count = usize::try_from(counts.blobs).map_err(|_| invariant())?;
    let total = blob
        .checked_add(blob_count)
        .ok_or(OwnedRootBundleError::ArenaCountOverflow)?;
    Ok(Offsets {
        list,
        object,
        blob,
        total,
    })
}

fn checked_index(offset: usize, id: u64, count: u64) -> Result<usize, OwnedRootBundleError> {
    if id >= count {
        return Err(invariant());
    }
    let id_usize = usize::try_from(id).map_err(|_| invariant())?;
    offset
        .checked_add(id_usize)
        .ok_or(OwnedRootBundleError::ArenaCountOverflow)
}

fn node_from_index(layout: &Layout, index: usize) -> Result<ArenaNode, OwnedRootBundleError> {
    if !super::super::bundle_limits::before(index, layout.total) {
        return Err(invariant());
    }
    if super::super::bundle_limits::before(index, layout.list_offset) {
        return node_symbol(index);
    }
    if super::super::bundle_limits::before(index, layout.object_offset) {
        return node_list(relative(index, layout.list_offset)?);
    }
    if super::super::bundle_limits::before(index, layout.blob_offset) {
        return node_object(relative(index, layout.object_offset)?);
    }
    node_blob(relative(index, layout.blob_offset)?)
}

fn node_symbol(index: usize) -> Result<ArenaNode, OwnedRootBundleError> {
    let id = u32::try_from(index).map_err(|_| invariant())?;
    Ok(ArenaNode::Symbol(SymbolId::new(id)))
}

fn node_list(offset: usize) -> Result<ArenaNode, OwnedRootBundleError> {
    let id = u32::try_from(offset).map_err(|_| invariant())?;
    Ok(ArenaNode::List(ListId::new(id)))
}

fn node_object(offset: usize) -> Result<ArenaNode, OwnedRootBundleError> {
    let id = u32::try_from(offset).map_err(|_| invariant())?;
    Ok(ArenaNode::Object(ObjectId::new(id)))
}

fn node_blob(offset: usize) -> Result<ArenaNode, OwnedRootBundleError> {
    let id = u64::try_from(offset).map_err(|_| invariant())?;
    Ok(ArenaNode::Blob(BlobId::new(id)))
}

pub(in crate::root_bundle) fn node_of(value: SlotValue) -> Option<ArenaNode> {
    match value {
        SlotValue::Null => None,
        SlotValue::Bool(_) => None,
        SlotValue::I64(_) => None,
        SlotValue::F64(_) => None,
        SlotValue::Symbol(id) => Some(ArenaNode::Symbol(id)),
        SlotValue::List(id) => Some(ArenaNode::List(id)),
        SlotValue::Object(id) => Some(ArenaNode::Object(id)),
        SlotValue::Blob(id) => Some(ArenaNode::Blob(id)),
    }
}

pub(in crate::root_bundle) fn invariant() -> OwnedRootBundleError {
    OwnedRootBundleError::Checkpoint(CoreError::InternalInvariantViolation {
        reason: "owned_root_graph_shape".into(),
    })
}

pub(in crate::root_bundle) fn reserve<T: Clone>(
    len: usize,
    value: T,
) -> Result<Vec<T>, OwnedRootBundleError> {
    let mut vec = Vec::new();
    vec.try_reserve_exact(len)
        .map_err(|_| OwnedRootBundleError::Checkpoint(CoreError::AllocationFailed))?;
    vec.resize(len, value);
    Ok(vec)
}
fn at(offset: usize, id: u32, count: u32) -> Result<usize, OwnedRootBundleError> {
    checked_index(offset, u64::from(id), u64::from(count))
}

fn relative(index: usize, offset: usize) -> Result<usize, OwnedRootBundleError> {
    index.checked_sub(offset).ok_or_else(invariant)
}

#[cfg(test)]
mod coordinate_tests;
