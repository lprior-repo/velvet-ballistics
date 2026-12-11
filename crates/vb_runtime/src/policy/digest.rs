//! Canonical input digest bound into every policy decision record.

use crate::{RuntimeError, RuntimeResult};
use vb_core::action::ActionTicket;
use vb_core::policy::{PolicyDigest, encode_taint_canonical};
use vb_core::value::Taint;

pub(super) fn compute_input_digest(
    input_bytes: &[u8],
    taint: Taint,
    ticket: ActionTicket,
) -> RuntimeResult<PolicyDigest> {
    let taint_byte = encode_taint_canonical(taint).ok_or_else(|| {
        let core = vb_core::errors::CoreError::InternalInvariantViolation {
            reason: "unknown taint variant".into(),
        };
        RuntimeError::Core {
            source: Box::new(core),
        }
    })?;

    let mut hasher = blake3::Hasher::new();
    hasher.update(b"velvet-ballistics:policy:input:");
    hasher.update(input_bytes);
    hasher.update(b"velvet-ballistics:policy:taint:");
    hasher.update(&[taint_byte]);
    hasher.update(b"velvet-ballistics:policy:ticket:");
    push_ticket_parts(&mut hasher, ticket);

    let result = hasher.finalize();
    let mut output = [0u8; 32];
    output.copy_from_slice(result.as_bytes());
    Ok(PolicyDigest::from_bytes(output))
}

fn push_ticket_parts(hasher: &mut blake3::Hasher, ticket: ActionTicket) {
    hasher.update(b"run:");
    hasher.update(&ticket.run.get().to_be_bytes());
    hasher.update(b"step:");
    hasher.update(&ticket.step.get().to_be_bytes());
    hasher.update(b"seq:");
    hasher.update(&ticket.seq.get().to_be_bytes());
    hasher.update(b"action:");
    hasher.update(&ticket.action.get().to_be_bytes());
    hasher.update(b"run_attempt:");
    hasher.update(&ticket.run_attempt.to_be_bytes());
    hasher.update(b"attempt:");
    hasher.update(&ticket.attempt.to_be_bytes());
    hasher.update(b"key:");
    hasher.update(&ticket.idempotency_key.to_be_bytes());
    hasher.update(b"capacity:");
    hasher.update(&ticket.capacity.to_be_bytes());
}
