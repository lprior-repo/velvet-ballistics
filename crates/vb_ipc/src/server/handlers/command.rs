#![forbid(unsafe_code)]

use vb_core::action::{ActionFailure, ActionFailureCode, RetryPolicy};
use vb_core::value::{SlotValue, Taint};
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::AskAnswer;

use super::{
    MAX_ACTION_ERROR_LEN, MAX_ACTION_OUTPUT_LEN, MAX_ANSWER_ASK_BYTES, decode_payload,
    sanitize_runtime_error,
};
use crate::server::IpcResponse;
use crate::server::ticket::{AnswerTarget, answer_target_from_ticket, payload_len};

pub fn handle_answer_ask(payload: &[u8], runtime: &mut Runtime) -> IpcResponse {
    let Ok(crate::IpcPayload::AnswerAskBound {
        run_id,
        ticket,
        boundary_seq,
        answer,
        taint,
    }) = decode_payload::<crate::IpcPayload>(payload)
    else {
        return IpcResponse::BadRequest;
    };
    if !crate::frame_size::admitted(answer.len(), MAX_ANSWER_ASK_BYTES) {
        return IpcResponse::PayloadError {
            diagnostic: crate::IpcError::PayloadDecodeFailed
                .diagnostic_code()
                .code(),
            message: String::from("answer payload exceeds maximum allowed size"),
        };
    }

    let Some(target) = answer_target_from_ticket(ticket) else {
        return IpcResponse::BadRequest;
    };
    let encoded_len = match u32::try_from(answer.len()) {
        Ok(len) => len,
        Err(_) => {
            return IpcResponse::RuntimeError {
                message: String::from("answer payload size exceeds u32::MAX"),
            };
        }
    };
    let value = match postcard::take_from_bytes::<SlotValue>(&answer) {
        Ok((v, [])) => v,
        Ok(_) | Err(_) => {
            return IpcResponse::RuntimeError {
                message: String::from("answer bytes are not valid postcard-encoded SlotValue"),
            };
        }
    };
    let pending = match target {
        AnswerTarget::Step(ask_step) => runtime.lookup_pending_ask_ticket(run_id, ask_step),
        AnswerTarget::Slot(slot) => runtime.lookup_pending_ask_ticket_for_slot(run_id, slot),
    };
    let Some(ticket) = pending.filter(|ticket| ticket.boundary_seq().get() == boundary_seq) else {
        return IpcResponse::BadRequest;
    };
    let answer_taint = taint.unwrap_or(Taint::Clean);
    if runtime
        .validate_slot_value(run_id, value, answer_taint)
        .is_err()
    {
        return IpcResponse::BadRequest;
    }
    let answer = AskAnswer {
        answer_slot: ticket.answer_slot(),
        ticket,
        value,
        taint: answer_taint,
        encoded_len,
    };

    match runtime.answer_ask_from_ipc(answer) {
        Ok(()) => IpcResponse::AcceptedRun {
            run_id: run_id.get(),
        },
        Err(e) => IpcResponse::RuntimeError {
            message: sanitize_runtime_error(&e),
        },
    }
}

pub fn handle_complete_action(payload: &[u8], runtime: &mut Runtime) -> IpcResponse {
    let Ok(crate::IpcPayload::CompleteActionTicket { ticket, output }) =
        decode_payload::<crate::IpcPayload>(payload)
    else {
        return IpcResponse::BadRequest;
    };

    if !crate::frame_size::admitted(output.len(), MAX_ACTION_OUTPUT_LEN) {
        return IpcResponse::PayloadError {
            diagnostic: crate::IpcError::PayloadDecodeFailed
                .diagnostic_code()
                .code(),
            message: String::from("action output exceeds maximum allowed size"),
        };
    }
    if !runtime.is_pending_action_ticket(ticket) {
        return IpcResponse::BadRequest;
    }
    let decoded_output = match decode_payload::<crate::IpcActionOutputPayload>(&output) {
        Ok(d) => d,
        Err(response) => return response,
    };
    if runtime
        .validate_slot_value(ticket.run, decoded_output.value, decoded_output.taint)
        .is_err()
    {
        return IpcResponse::BadRequest;
    }
    let Some(output_len) = postcard::serialize_with_flavor(
        &decoded_output.value,
        postcard::ser_flavors::Size::default(),
    )
    .ok()
    .and_then(|len| u32::try_from(len).ok()) else {
        return IpcResponse::PayloadError {
            diagnostic: crate::IpcError::PayloadEncodeFailed
                .diagnostic_code()
                .code(),
            message: crate::IpcError::PayloadEncodeFailed.to_string(),
        };
    };
    match runtime.complete_action_from_ipc(ticket, decoded_output.into_action_output(output_len)) {
        Ok(()) => IpcResponse::AcceptedRun {
            run_id: ticket.run.get(),
        },
        Err(e) if complete_refusal_is_ownership(&e) => IpcResponse::BadRequest,
        Err(e) => IpcResponse::RuntimeError {
            message: sanitize_runtime_error(&e),
        },
    }
}

/// The ticket was checked as pending before the runtime call, so only the
/// fence, attempt, run and gate checks can still refuse ownership. A
/// `InvalidActionCompletion` here comes from the output preflight (wrong
/// output slot, taint downgrade, action mismatch) and is a payload error.
fn complete_refusal_is_ownership(error: &vb_runtime::RuntimeError) -> bool {
    error.is_action_ownership_refusal()
        && !matches!(error, vb_runtime::RuntimeError::InvalidActionCompletion)
}

pub fn handle_submit_bound_gate_decision(payload: &[u8], runtime: &mut Runtime) -> IpcResponse {
    let Ok(crate::IpcPayload::SubmitBoundGateDecision { run_id, input }) =
        decode_payload::<crate::IpcPayload>(payload)
    else {
        return IpcResponse::BadRequest;
    };
    match runtime.submit_bound_gate_decision_from_local_socket(run_id, input) {
        Ok(()) => IpcResponse::AcceptedRun {
            run_id: run_id.get(),
        },
        Err(e) => IpcResponse::RuntimeError {
            message: sanitize_runtime_error(&e),
        },
    }
}

pub fn handle_fail_action(payload: &[u8], runtime: &mut Runtime) -> IpcResponse {
    let Ok(crate::IpcPayload::FailActionTicket { ticket, error }) =
        decode_payload::<crate::IpcPayload>(payload)
    else {
        return IpcResponse::BadRequest;
    };

    if !crate::frame_size::admitted(error.len(), MAX_ACTION_ERROR_LEN) {
        return IpcResponse::PayloadError {
            diagnostic: crate::IpcError::PayloadDecodeFailed
                .diagnostic_code()
                .code(),
            message: String::from("action error payload exceeds maximum allowed size"),
        };
    }
    if !runtime.is_pending_action_ticket(ticket) {
        return IpcResponse::BadRequest;
    }
    let failure = ActionFailure {
        code: ActionFailureCode::Unknown,
        retry_policy: RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: payload_len(error.len()),
    };

    match runtime.fail_action_from_ipc(ticket, failure) {
        Ok(()) => IpcResponse::AcceptedRun {
            run_id: ticket.run.get(),
        },
        Err(e) if e.is_action_ownership_refusal() => IpcResponse::BadRequest,
        Err(e) => IpcResponse::RuntimeError {
            message: sanitize_runtime_error(&e),
        },
    }
}

#[test]
fn completion_preflight_is_not_a_stale_owner() {
    use vb_runtime::RuntimeError;

    assert!(complete_refusal_is_ownership(&RuntimeError::RunNotFound));
    assert!(!complete_refusal_is_ownership(
        &RuntimeError::InvalidActionCompletion
    ));
    assert!(!complete_refusal_is_ownership(&RuntimeError::QueueFull));
}
