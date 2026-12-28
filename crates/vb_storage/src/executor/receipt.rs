use super::{ExecutorError, RegisterGrant};
use serde::{Deserialize, Serialize};
use vb_core::action_pack::{ActionPackDigest, CapabilityScopeSpec, InputDigest, ReceiptDigest};
use vb_core::{ActionId, ActionTicket, RunId, SeqNo, StepIdx, WorkflowDigest};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Invocation {
    run: RunId,
    step: StepIdx,
    seq: SeqNo,
    action: ActionId,
    key: u128,
}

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct ReceiptBody {
    pub invocation: Invocation,
    pub artifact: WorkflowDigest,
    pub pack: ActionPackDigest,
    pub scope: CapabilityScopeSpec,
    pub input: InputDigest,
    pub value: i64,
    pub effect_ordinal: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct ReceiptRecord {
    pub body: ReceiptBody,
    pub digest: ReceiptDigest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisterReceipt(pub(super) ReceiptRecord);

impl RegisterReceipt {
    pub const fn value(&self) -> i64 {
        self.0.body.value
    }
    pub const fn effect_ordinal(&self) -> u64 {
        self.0.body.effect_ordinal
    }
    pub const fn digest(&self) -> ReceiptDigest {
        self.0.digest
    }
}

pub(super) fn hash(bytes: &[u8]) -> WorkflowDigest {
    WorkflowDigest::from_bytes(blake3::hash(bytes).into())
}

pub(super) fn input_digest(value: i64) -> InputDigest {
    InputDigest::from_digest(hash(&value.to_le_bytes()))
}

pub(super) fn receipt_key(ticket: ActionTicket) -> Result<[u8; 32], ExecutorError> {
    let bytes = postcard::to_allocvec(&Invocation::from(ticket))?;
    Ok(blake3::hash(&bytes).into())
}

pub(super) fn record(
    grant: &RegisterGrant,
    value: i64,
    ordinal: u64,
) -> Result<ReceiptRecord, ExecutorError> {
    let body = ReceiptBody {
        invocation: grant.ticket.into(),
        artifact: grant.artifact,
        pack: grant.pack,
        scope: grant.scope,
        input: input_digest(value),
        value,
        effect_ordinal: ordinal,
    };
    let digest = ReceiptDigest::from_digest(hash(&postcard::to_allocvec(&body)?));
    Ok(ReceiptRecord { body, digest })
}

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

#[test]
fn receipt_input_and_invocation_bytes() -> Result<(), Box<dyn std::error::Error>> {
    let mut ticket = super::test_support::scratch_grant().ticket;
    for bit in 0..64 {
        let raw = 1u64 << bit;
        let value = i64::from_ne_bytes(raw.to_ne_bytes());
        let mut bytes = raw.to_be_bytes();
        bytes.reverse();
        if input_digest(value).digest().as_bytes() != *blake3::hash(&bytes).as_bytes() {
            return Err("input byte order".into());
        }
        ticket.run = RunId::new(raw);
        let invocation = (
            ticket.run,
            ticket.step,
            ticket.seq,
            ticket.action,
            ticket.idempotency_key,
        );
        let reference = blake3::hash(&postcard::to_allocvec(&invocation)?);
        let mut retry = ticket;
        retry.attempt = 2;
        retry.fencing_token = raw;
        if receipt_key(ticket)? != *reference.as_bytes()
            || receipt_key(retry)? != receipt_key(ticket)?
        {
            return Err("receipt invocation binding".into());
        }
    }
    Ok(())
}
