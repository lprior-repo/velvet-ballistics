use crate::shard::types::RunState;
use crate::{RuntimeError, RuntimeResult};
use vb_core::CompiledNodeKind;
use vb_core::action::{ActionOutputReady, ActionTicket};
use vb_core::{SlotIdx, SlotValue, Taint};

pub(super) fn validate_action_input(
    state: &RunState,
    ticket: ActionTicket,
) -> RuntimeResult<SlotIdx> {
    let node = state
        .workflow
        .node(ticket.step)
        .ok_or(RuntimeError::InvalidActionCompletion)?;
    let CompiledNodeKind::Do { action, input } = node.kind else {
        return Err(RuntimeError::InvalidActionCompletion);
    };
    let input_taint = state
        .frame
        .read_taint(input)
        .map_err(|_| RuntimeError::InvalidActionCompletion)?;
    if action != ticket.action || input_taint != Taint::Clean {
        return Err(RuntimeError::InvalidActionCompletion);
    }
    Ok(input)
}

pub(super) fn read_slot_i64(state: &RunState, slot: SlotIdx) -> RuntimeResult<i64> {
    let SlotValue::I64(value) = state
        .frame
        .read_slot(slot)
        .map_err(|_| RuntimeError::InvalidActionCompletion)?
    else {
        return Err(RuntimeError::InvalidActionCompletion);
    };
    Ok(*value)
}

pub(super) fn resolve_action_input(
    state: &RunState,
    ticket: ActionTicket,
) -> RuntimeResult<(i64, Taint)> {
    let input = validate_action_input(state, ticket)?;
    let value = read_slot_i64(state, input)?;
    Ok((value, Taint::Clean))
}

pub(super) fn encode_action_input(value: i64) -> RuntimeResult<Vec<u8>> {
    postcard::to_allocvec(&SlotValue::I64(value)).map_err(|_| RuntimeError::EncodeFailed)
}

pub(super) fn build_action_output(
    state: &RunState,
    ticket: ActionTicket,
    value: i64,
    encoded: &[u8],
) -> RuntimeResult<ActionOutputReady> {
    let node = state
        .workflow
        .node(ticket.step)
        .ok_or(RuntimeError::InvalidActionCompletion)?;
    let output_slot = node
        .output
        .slot()
        .ok_or(RuntimeError::InvalidActionCompletion)?;
    let encoded_len = u32::try_from(encoded.len()).map_err(|_| RuntimeError::EncodeFailed)?;
    Ok(ActionOutputReady {
        output_slot,
        value: SlotValue::I64(value),
        taint: Taint::Clean,
        encoded_len,
    })
}
