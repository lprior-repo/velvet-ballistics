const CALLS: [&str; 4] = ["receipt_guard::room", "receipt_guard::bounded", "receipt_guard::intact", "receipt_guard::reusable"];
#[path = "crates/vb_storage/src/executor/register.rs"]
mod register {
impl FjallRegister {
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
}
#[path = "crates/vb_storage/src/executor/receipt.rs"]
mod receipt {
pub(super) fn validate_record(record: &ReceiptRecord) -> Result<(), ExecutorError> {
    let input = record.body.input == input_digest(record.body.value);
    // Preserve error precedence: never serialize a body with a mismatched input.
    let digest = input
        && record.digest == ReceiptDigest::from_digest(hash(&postcard::to_allocvec(&record.body)?));
    if !crate::receipt_guard::intact(input, digest, record.body.effect_ordinal) {
        return Err(ExecutorError::Corrupt);
    }
    Ok(())
}
}
#[path = "crates/vb_storage/src/executor/receipt.rs"]
mod endpoint_receipt_key {
pub(super) fn receipt_key(ticket: ActionTicket) -> Result<[u8; 32], ExecutorError> {
    let bytes = postcard::to_allocvec(&Invocation::from(ticket))?;
    Ok(blake3::hash(&bytes).into())
}
}
#[path = "crates/vb_storage/src/executor/receipt.rs"]
mod endpoint_from {
impl From<ActionTicket> for Invocation {
    fn from(ticket: ActionTicket) -> Self {
        Self {
            run: ticket.run,
            step: ticket.step,
            seq: ticket.seq,
            action: ticket.action,
            key: ticket.idempotency_key,
        }
    }
}
}
