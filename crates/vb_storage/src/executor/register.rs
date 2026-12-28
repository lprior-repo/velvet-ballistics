use super::receipt::{self, ReceiptRecord};
use super::{ExecutorError, RegisterGrant, RegisterReceipt};
use crate::disk::Disk;
use fjall::{Database, Keyspace, KeyspaceCreateOptions};
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Instant};
use vb_core::ActionTicket;
use vb_core::action_pack::CapabilityScopeSpec;

const MAX_RECEIPTS: u32 = 4096;
const MAX_RECEIPT_BYTES: usize = 512;

#[derive(Serialize, Deserialize)]
struct Metadata {
    schema: u16,
    capacity: u32,
    count: u32,
    effects: u64,
}

pub struct FjallRegister {
    db: Database,
    disk: Disk,
    targets: Keyspace,
    receipts: Keyspace,
    metadata: Keyspace,
    capacity: u32,
}

impl FjallRegister {
    pub fn open(path: &Path, capacity: u32) -> Result<Self, ExecutorError> {
        if capacity == 0 || capacity > MAX_RECEIPTS {
            return Err(ExecutorError::Capacity);
        }
        let db = Database::builder(path).open()?;
        let targets = db.keyspace("register_targets_v1", KeyspaceCreateOptions::default)?;
        let receipts = db.keyspace("register_receipts_v1", KeyspaceCreateOptions::default)?;
        let metadata = db.keyspace("register_metadata_v1", KeyspaceCreateOptions::default)?;
        let store = Self {
            db,
            disk: Disk::new(path),
            targets,
            receipts,
            metadata,
            capacity,
        };
        store.check_metadata()?;
        Ok(store)
    }

    pub fn execute(
        &mut self,
        grant: &RegisterGrant,
        ticket: ActionTicket,
        value: i64,
    ) -> Result<RegisterReceipt, ExecutorError> {
        let started = Instant::now();
        grant.validate(ticket)?;
        let result = match self.lookup(grant, value)? {
            Some(receipt) => receipt,
            None => self.commit_effect(grant, value)?,
        };
        self.disk.sync(&self.db)?;
        if started.elapsed().as_millis() > u128::from(grant.timeout_ms) {
            return Err(ExecutorError::Timeout);
        }
        Ok(result)
    }

    pub fn reconcile(
        &mut self,
        grant: &RegisterGrant,
        ticket: ActionTicket,
        value: i64,
    ) -> Result<RegisterReceipt, ExecutorError> {
        grant.validate(ticket)?;
        let receipt = self
            .lookup(grant, value)?
            .ok_or(ExecutorError::ReceiptMissing)?;
        self.disk.sync(&self.db)?;
        Ok(receipt)
    }

    pub fn value(&self, scope: CapabilityScopeSpec) -> Result<Option<i64>, ExecutorError> {
        self.targets
            .get(target_key(scope)?)?
            .map(|bytes| {
                if bytes.len() > 16 {
                    return Err(ExecutorError::Corrupt);
                }
                let (val, rest) = postcard::take_from_bytes::<i64>(&bytes)?;
                if !rest.is_empty() {
                    return Err(ExecutorError::Corrupt);
                }
                Ok(val)
            })
            .transpose()
    }

    pub fn effect_count(&self) -> Result<u64, ExecutorError> {
        Ok(self.load_metadata()?.effects)
    }

    fn load_metadata(&self) -> Result<Metadata, ExecutorError> {
        let Some(bytes) = self.metadata.get(b"state")? else {
            return Ok(Metadata {
                schema: 1,
                capacity: self.capacity,
                count: 0,
                effects: 0,
            });
        };
        if bytes.len() > 64 {
            return Err(ExecutorError::Corrupt);
        }
        let (meta, rest) = postcard::take_from_bytes::<Metadata>(&bytes)?;
        if !rest.is_empty() {
            return Err(ExecutorError::Corrupt);
        }
        Ok(meta)
    }

    fn check_metadata(&self) -> Result<(), ExecutorError> {
        let meta = self.load_metadata()?;
        if meta.schema != 1
            || meta.capacity != self.capacity
            || meta.count > meta.capacity
            || meta.effects != u64::from(meta.count)
        {
            return Err(ExecutorError::Corrupt);
        }
        let limit = usize::try_from(self.capacity).map_err(|_| ExecutorError::Capacity)?;
        let observed = self
            .receipts
            .iter()
            .take(limit.saturating_add(1))
            .try_fold(0_u32, |count, guard| {
                guard.key()?;
                count.checked_add(1).ok_or(ExecutorError::Capacity)
            })?;
        if observed != meta.count {
            return Err(ExecutorError::Corrupt);
        }
        Ok(())
    }

    fn lookup(
        &self,
        grant: &RegisterGrant,
        value: i64,
    ) -> Result<Option<RegisterReceipt>, ExecutorError> {
        let Some(bytes) = self.receipts.get(receipt::receipt_key(grant.ticket)?)? else {
            return Ok(None);
        };
        if !crate::receipt_guard::bounded(bytes.len(), MAX_RECEIPT_BYTES) {
            return Err(ExecutorError::Corrupt);
        }
        let (record, rest): (ReceiptRecord, _) = postcard::take_from_bytes(&bytes)?;
        if !rest.is_empty() {
            return Err(ExecutorError::Corrupt);
        }
        receipt::validate_record(&record)?;
        let expected = receipt::record(grant, value, record.body.effect_ordinal)?;
        if !crate::receipt_guard::reusable(rest.is_empty(), record == expected) {
            return Err(ExecutorError::ReceiptConflict);
        }
        Ok(Some(RegisterReceipt(record)))
    }

    #[cfg(test)]
    pub(super) fn unsynced_bytes(&self) -> std::io::Result<u64> {
        self.disk.unsynced_bytes(&self.db)
    }

    #[cfg(test)]
    pub(super) fn commit_effect_for_crash_test(
        &mut self,
        grant: &RegisterGrant,
        value: i64,
    ) -> Result<RegisterReceipt, ExecutorError> {
        self.commit_effect(grant, value)
    }

    fn commit_effect(
        &mut self,
        grant: &RegisterGrant,
        value: i64,
    ) -> Result<RegisterReceipt, ExecutorError> {
        let meta = self.load_metadata()?;
        if !crate::receipt_guard::room(meta.count, self.capacity) {
            return Err(ExecutorError::Capacity);
        }
        let count = meta.count.checked_add(1).ok_or(ExecutorError::Capacity)?;
        let effects = meta.effects.checked_add(1).ok_or(ExecutorError::Capacity)?;
        let record = receipt::record(grant, value, effects)?;
        let encoded = postcard::to_allocvec(&record)?;
        if !crate::receipt_guard::bounded(encoded.len(), MAX_RECEIPT_BYTES) {
            return Err(ExecutorError::Capacity);
        }
        let mut batch = self.db.batch();
        batch.insert(
            &self.targets,
            target_key(grant.scope)?,
            postcard::to_allocvec(&value)?,
        );
        batch.insert(&self.receipts, receipt::receipt_key(grant.ticket)?, encoded);
        let next = Metadata {
            schema: 1,
            capacity: self.capacity,
            count,
            effects,
        };
        batch.insert(&self.metadata, b"state", postcard::to_allocvec(&next)?);
        batch.commit()?;
        Ok(RegisterReceipt(record))
    }
}

fn target_key(scope: CapabilityScopeSpec) -> Result<Vec<u8>, ExecutorError> {
    Ok(postcard::to_allocvec(&scope)?)
}

#[test]
fn register_metadata_and_scope_bytes() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let register = FjallRegister::open(dir.path(), 4)?;
    let initial = register.load_metadata()?;
    if (
        initial.schema,
        initial.capacity,
        initial.count,
        initial.effects,
    ) != (1, 4, 0, 0)
    {
        return Err("initial metadata".into());
    }
    for raw in [0, 1, 127, 128, 16383, 16384, u64::MAX] {
        let scope = CapabilityScopeSpec {
            namespace: raw,
            key: !raw,
        };
        let expected = postcard::to_allocvec(&(raw, !raw))?;
        if target_key(scope)? != expected {
            return Err("scope bytes".into());
        }
        let mut bytes = postcard::to_allocvec(&(1u16, 4u32, 2u32, raw))?;
        register.metadata.insert(b"state", bytes.clone())?;
        let decoded = register.load_metadata()?;
        if (
            decoded.schema,
            decoded.capacity,
            decoded.count,
            decoded.effects,
        ) != (1, 4, 2, raw)
        {
            return Err("metadata bytes".into());
        }
        bytes.push(0);
        register.metadata.insert(b"state", bytes)?;
        if !matches!(register.load_metadata(), Err(ExecutorError::Corrupt)) {
            return Err("trailing metadata".into());
        }
    }
    register.metadata.insert(b"state", vec![0xff; 65])?;
    if !matches!(register.load_metadata(), Err(ExecutorError::Corrupt)) {
        return Err("metadata size".into());
    }
    Ok(())
}
