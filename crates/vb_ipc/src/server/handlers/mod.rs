#![forbid(unsafe_code)]
//! IPC command handlers dispatched by the server.

#![allow(unused_imports)]

pub mod command;
pub mod queries;
pub mod runs;
pub mod session;

pub use command::{
    handle_answer_ask, handle_complete_action, handle_fail_action,
    handle_submit_bound_gate_decision,
};
pub use queries::{handle_cancel_run, handle_inspect_run, handle_list_events};
pub use runs::{handle_submit_run, handle_submit_run_inline};
pub use session::{handle_health, handle_ping, handle_shutdown};

use crate::server::IpcResponse;

/// Decodes a postcard-encoded payload, rejecting trailing bytes, and preserves the typed IPC decode error.
pub fn decode_payload<T: serde::de::DeserializeOwned>(payload: &[u8]) -> Result<T, IpcResponse> {
    let (decoded, remainder) = postcard::take_from_bytes(payload)
        .map_err(|_| ipc_error_response(crate::IpcError::PayloadDecodeFailed))?;
    if !remainder.is_empty() {
        return Err(ipc_error_response(crate::IpcError::PayloadDecodeFailed));
    }
    Ok(decoded)
}

fn ipc_error_response(error: crate::IpcError) -> IpcResponse {
    IpcResponse::PayloadError {
        diagnostic: error.diagnostic_code().code(),
        message: error.to_string(),
    }
}

/// Maximum length for a sanitized runtime error message returned to IPC clients.
const MAX_RUNTIME_ERROR_LEN: usize = 256;

/// Maximum allowed size for the `SubmitRunPayload.input` field.
/// Prevents unbounded allocation from deserialized input bytes.
const MAX_SUBMIT_INPUT_LEN: usize = 65536;

/// Maximum allowed size for `CompleteAction.output` payload bytes.
const MAX_ACTION_OUTPUT_LEN: usize = 65536;

/// Maximum allowed size for `FailAction.error` payload bytes.
const MAX_ACTION_ERROR_LEN: usize = 65536;

/// Maximum allowed size for the `AnswerAsk.answer` payload bytes.
/// Prevents unbounded deserialization of unused answer data.
const MAX_ANSWER_ASK_BYTES: usize = 65536;

/// Sanitizes a runtime error message before returning it to an IPC client.
///
/// Truncates the message to a fixed maximum length to prevent accidental
/// leakage of large internal diagnostics over the IPC channel.  The truncation
/// preserves the first `MAX_RUNTIME_ERROR_LEN` characters and appends an
/// ellipsis indicator when the original message was longer.
pub(crate) fn sanitize_runtime_error(e: &dyn std::fmt::Display) -> String {
    let full = e.to_string();
    if full.chars().nth(MAX_RUNTIME_ERROR_LEN).is_none() {
        return full;
    }
    let mut truncated: String = full.chars().take(MAX_RUNTIME_ERROR_LEN).collect();
    truncated.push_str("...");
    truncated
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::num::NonZeroUsize;
    use vb_core::RunId;
    use vb_core::value::SlotValue;
    use vb_runtime::runtime::Runtime;
    use vb_runtime::shard::ShardConfig;

    fn make_runtime() -> Option<Runtime> {
        let mut config = ShardConfig::default();
        config.policy = vb_core::policy::RuntimePolicy::Relaxed;
        Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, config).ok()
    }

    #[test]
    fn decode_payload_rejects_trailing_bytes() {
        let encoded = postcard::to_allocvec(&crate::IpcPayload::CancelRun {
            run_id: RunId::new(1),
        });
        assert!(encoded.is_ok(), "encoding CancelRun should succeed");
        let Ok(mut bytes) = encoded else {
            return;
        };
        bytes.push(0xAA);
        let result = decode_payload::<crate::IpcPayload>(&bytes);
        assert_eq!(
            result,
            Err(ipc_error_response(crate::IpcError::PayloadDecodeFailed))
        );
    }

    #[test]
    fn sanitize_runtime_error_preserves_multibyte_utf8_within_char_limit() {
        let msg = "\u{00E9}".repeat(200);
        assert!(msg.len() > MAX_RUNTIME_ERROR_LEN);
        let sanitized = sanitize_runtime_error(&msg);
        assert_eq!(sanitized, msg);
    }

    #[test]
    fn sanitize_runtime_error_truncates_beyond_char_limit() {
        let msg = "a".repeat(MAX_RUNTIME_ERROR_LEN.saturating_add(10));
        let sanitized = sanitize_runtime_error(&msg);
        assert!(sanitized.ends_with("..."));
        assert_eq!(
            sanitized.chars().count(),
            MAX_RUNTIME_ERROR_LEN.saturating_add(3)
        );
    }

    #[test]
    fn handle_answer_ask_rejects_trailing_bytes_in_slot_value() {
        let runtime = make_runtime();
        assert!(runtime.is_some(), "runtime construction should succeed");
        let Some(mut runtime) = runtime else {
            return;
        };
        let encoded_answer = postcard::to_allocvec(&SlotValue::I64(7));
        assert!(encoded_answer.is_ok());
        let Ok(mut answer_bytes) = encoded_answer else {
            return;
        };
        answer_bytes.push(0xFF);
        let payload = postcard::to_allocvec(&crate::IpcPayload::AnswerAsk {
            run_id: RunId::new(1),
            ticket: 0,
            answer: answer_bytes,
            taint: None,
        });
        assert!(payload.is_ok());
        let Ok(payload_bytes) = payload else {
            return;
        };
        let response = handle_answer_ask(&payload_bytes, &mut runtime);
        assert_eq!(
            response,
            IpcResponse::RuntimeError {
                message: String::from("answer bytes are not valid postcard-encoded SlotValue"),
            }
        );
    }

    #[test]
    fn handle_complete_action_rejects_oversized_output_before_ticket_lookup() {
        let runtime = make_runtime();
        assert!(runtime.is_some(), "runtime construction should succeed");
        let Some(mut runtime) = runtime else {
            return;
        };
        let oversized = vec![0u8; MAX_ACTION_OUTPUT_LEN.saturating_add(1)];
        let payload = postcard::to_allocvec(&crate::IpcPayload::CompleteAction {
            run_id: RunId::new(999),
            ticket: 0,
            output: oversized,
        });
        assert!(payload.is_ok());
        let Ok(payload_bytes) = payload else {
            return;
        };
        let response = handle_complete_action(&payload_bytes, &mut runtime);
        assert_eq!(
            response,
            IpcResponse::PayloadError {
                diagnostic: crate::IpcError::PayloadDecodeFailed
                    .diagnostic_code()
                    .code(),
                message: String::from("action output exceeds maximum allowed size"),
            }
        );
    }

    #[test]
    fn handle_fail_action_rejects_oversized_error_before_ticket_lookup() {
        let runtime = make_runtime();
        assert!(runtime.is_some(), "runtime construction should succeed");
        let Some(mut runtime) = runtime else {
            return;
        };
        let oversized = vec![0u8; MAX_ACTION_ERROR_LEN.saturating_add(1)];
        let payload = postcard::to_allocvec(&crate::IpcPayload::FailAction {
            run_id: RunId::new(999),
            ticket: 0,
            error: oversized,
        });
        assert!(payload.is_ok());
        let Ok(payload_bytes) = payload else {
            return;
        };
        let response = handle_fail_action(&payload_bytes, &mut runtime);
        assert_eq!(
            response,
            IpcResponse::PayloadError {
                diagnostic: crate::IpcError::PayloadDecodeFailed
                    .diagnostic_code()
                    .code(),
                message: String::from("action error payload exceeds maximum allowed size"),
            }
        );
    }
}
