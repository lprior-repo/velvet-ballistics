use crate::errors::{CoreError, CoreResult};
use crate::ids::{BlobId, ListId, ObjectId, SymbolId};
use crate::value::{SlotValue, Taint};
use bytes::Bytes;
use indexmap::IndexMap;

use super::ValueStore;
use super::blobs::{next_blob_id, validate_blob_len};
use super::lists::{next_list_id, validate_list_len};
use super::objects::{ObjectField, next_object_id, validate_object_len};
use super::symbols::{next_symbol_id, validate_symbol_len};
use super::usage::reserve_one;

impl ValueStore {
    pub fn insert_symbol(&mut self, value: impl Into<Box<str>>) -> CoreResult<SymbolId> {
        let value = value.into();
        validate_symbol_len(value.len())?;
        self.check_arena_cap()?;
        let charge = self.usage.charge_text(value.len())?;
        let id = next_symbol_id(self.symbols.len())?;
        reserve_one(&mut self.symbols)?;
        self.symbols.push(value);
        self.usage.add(charge);
        Ok(id)
    }

    pub fn insert_list(&mut self, values: impl Into<Box<[SlotValue]>>) -> CoreResult<ListId> {
        let values = values.into();
        validate_list_len(values.len())?;
        self.check_arena_cap()?;
        self.usage.charge_list(&values)?;
        let mut taints = Vec::new();
        taints
            .try_reserve_exact(values.len())
            .map_err(|_| CoreError::AllocationFailed)?;
        taints.resize(values.len(), Taint::Clean);
        self.insert_list_with_taint(values, taints.into_boxed_slice())
    }

    pub fn insert_list_with_taint(
        &mut self,
        values: Box<[SlotValue]>,
        taints: Box<[Taint]>,
    ) -> CoreResult<ListId> {
        validate_list_len(values.len())?;
        if taints.len() != values.len() {
            return Err(CoreError::InternalInvariantViolation {
                reason: "list values and taints length mismatch".into(),
            });
        }
        self.check_arena_cap()?;
        let charge = self.usage.charge_list(&values)?;
        let id = next_list_id(self.lists.len())?;
        self.usage.reserve_list()?;
        reserve_one(&mut self.list_taints)?;
        reserve_one(&mut self.lists)?;
        self.usage.add_list(values.len(), charge);
        self.list_taints.push(taints);
        self.lists.push(values);
        Ok(id)
    }

    pub fn insert_object(&mut self, fields: impl Into<Box<[ObjectField]>>) -> CoreResult<ObjectId> {
        let fields = fields.into();
        validate_object_len(fields.len())?;
        self.check_arena_cap()?;
        let charge = self.usage.charge_object(&fields)?;
        let id = next_object_id(self.objects.len())?;
        let mut index = IndexMap::new();
        let mut taint_index = IndexMap::new();
        for field in &fields {
            index.entry(field.key).or_insert(field.value);
            taint_index.entry(field.key).or_insert(field.taint);
        }
        self.usage.reserve_object()?;
        reserve_one(&mut self.object_field_index)?;
        reserve_one(&mut self.object_taint_index)?;
        reserve_one(&mut self.objects)?;
        self.object_field_index.push(index);
        self.object_taint_index.push(taint_index);
        self.objects.push(fields);
        self.usage.add_object(charge);
        Ok(id)
    }

    pub fn insert_blob(&mut self, bytes: impl Into<Bytes>) -> CoreResult<BlobId> {
        let bytes = bytes.into();
        validate_blob_len(bytes.len())?;
        self.check_arena_cap()?;
        let charge = self.usage.charge_text(bytes.len())?;
        let id = next_blob_id(self.blobs.len())?;
        reserve_one(&mut self.blobs)?;
        self.blobs.push(bytes);
        self.usage.add(charge);
        Ok(id)
    }
}
