#![forbid(unsafe_code)]

use crate::workflow::ResourceContract;

#[must_use]
pub fn encode_contract_bytes(contract: &ResourceContract) -> Vec<u8> {
    let mut buf = Vec::with_capacity(512);
    buf.extend_from_slice(b"resource_contract");

    buf.extend_from_slice(b"max_steps");
    buf.extend_from_slice(&contract.max_steps.to_le_bytes());

    buf.extend_from_slice(b"max_slots");
    buf.extend_from_slice(&contract.max_slots.to_le_bytes());

    buf.extend_from_slice(b"max_constants");
    buf.extend_from_slice(&contract.max_constants.to_le_bytes());

    buf.extend_from_slice(b"max_accessors");
    buf.extend_from_slice(&contract.max_accessors.to_le_bytes());

    buf.extend_from_slice(b"max_expressions");
    buf.extend_from_slice(&contract.max_expressions.to_le_bytes());

    buf.extend_from_slice(b"max_expr_stack");
    buf.extend_from_slice(&[contract.max_expr_stack]);

    buf.extend_from_slice(b"max_step_budget_per_tick");
    buf.extend_from_slice(&contract.max_step_budget_per_tick.to_le_bytes());

    buf.extend_from_slice(b"max_transitions_per_tick");
    buf.extend_from_slice(&contract.max_transitions_per_tick.to_le_bytes());

    buf.extend_from_slice(b"max_input_bytes");
    buf.extend_from_slice(&contract.max_input_bytes.to_le_bytes());

    buf.extend_from_slice(b"max_output_bytes");
    buf.extend_from_slice(&contract.max_output_bytes.to_le_bytes());

    buf.extend_from_slice(b"max_blob_bytes");
    buf.extend_from_slice(&contract.max_blob_bytes.to_le_bytes());

    buf.extend_from_slice(b"max_ipc_payload_bytes");
    buf.extend_from_slice(&contract.max_ipc_payload_bytes.to_le_bytes());

    buf.extend_from_slice(b"max_retry_attempts");
    buf.extend_from_slice(&contract.max_retry_attempts.to_le_bytes());

    buf.extend_from_slice(b"max_fanout");
    buf.extend_from_slice(&contract.max_fanout.to_le_bytes());

    buf.extend_from_slice(b"max_collect_items");
    buf.extend_from_slice(&contract.max_collect_items.to_le_bytes());

    buf.extend_from_slice(b"max_queue_depth");
    buf.extend_from_slice(&contract.max_queue_depth.to_le_bytes());

    buf.extend_from_slice(b"max_journal_batch_bytes");
    buf.extend_from_slice(&contract.max_journal_batch_bytes.to_le_bytes());

    buf.extend_from_slice(b"allows_secret_results");
    buf.push(u8::from(contract.allows_secret_results.allows()));

    buf
}

#[cfg(test)]
#[path = "contract_encoding/tests.rs"]
mod tests;
