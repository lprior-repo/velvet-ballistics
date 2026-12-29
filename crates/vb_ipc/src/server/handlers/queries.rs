#![forbid(unsafe_code)]

use vb_runtime::runtime::Runtime;

use super::{decode_payload, sanitize_runtime_error};
use crate::server::IpcResponse;
use crate::server::trace::typed_events_response;

pub fn handle_cancel_run(payload: &[u8], runtime: &mut Runtime) -> IpcResponse {
    let Ok(crate::IpcPayload::CancelRun { run_id }) = decode_payload::<crate::IpcPayload>(payload)
    else {
        return IpcResponse::BadRequest;
    };

    match runtime.cancel_run_from_ipc(run_id) {
        Ok(()) => IpcResponse::AcceptedRun {
            run_id: run_id.get(),
        },
        Err(e) => IpcResponse::RuntimeError {
            message: sanitize_runtime_error(&e),
        },
    }
}

pub fn handle_inspect_run(payload: &[u8], runtime: &mut Runtime) -> IpcResponse {
    let Ok(crate::IpcPayload::InspectRun { run_id }) = decode_payload::<crate::IpcPayload>(payload)
    else {
        return IpcResponse::BadRequest;
    };

    // A terminal run can already be absent from the live snapshot table.
    if runtime.retry_withheld(run_id) == Some(vb_runtime::shard::RetryWithheld::HistoryFull) {
        return IpcResponse::RuntimeError {
            message: String::from("history full: cannot redrive, use retry --from-start"),
        };
    }
    match runtime.snapshot_run(run_id, 0) {
        Ok(vb_runtime::shard::InspectResponse::Found(snapshot)) => IpcResponse::Inspected {
            run_id: snapshot.run.get(),
        },
        Ok(vb_runtime::shard::InspectResponse::NotFound { .. }) => IpcResponse::RuntimeError {
            message: String::from("run not found"),
        },
        #[allow(unreachable_code)]
        Ok(_) => IpcResponse::RuntimeError {
            message: String::from("unknown inspect response variant"),
        },
        Err(e) => IpcResponse::RuntimeError {
            message: sanitize_runtime_error(&e),
        },
    }
}

pub fn handle_inspect_pending_ask(payload: &[u8], runtime: &Runtime) -> IpcResponse {
    let Ok(crate::IpcPayload::InspectPendingAsk { run_id }) =
        decode_payload::<crate::IpcPayload>(payload)
    else {
        return IpcResponse::BadRequest;
    };

    runtime
        .current_pending_ask_ticket(run_id)
        .map_or(IpcResponse::NoPendingAsk, |ticket| {
            IpcResponse::PendingAsk {
                run_id: ticket.run().get(),
                ask_step: ticket.ask_step(),
                answer_slot: ticket.answer_slot(),
                boundary_seq: ticket.boundary_seq().get(),
            }
        })
}

pub fn handle_list_events(payload: &[u8], runtime: &mut Runtime) -> IpcResponse {
    let Ok(crate::IpcPayload::ListEvents {
        run_id,
        from_sequence,
    }) = decode_payload::<crate::IpcPayload>(payload)
    else {
        return IpcResponse::BadRequest;
    };

    match runtime.numbered_events(run_id) {
        Ok(events) => typed_events_response(&events, from_sequence),
        Err(e) => IpcResponse::RuntimeError {
            message: sanitize_runtime_error(&e),
        },
    }
}

pub fn handle_list_set_aside(payload: &[u8], runtime: &Runtime) -> IpcResponse {
    let Ok(crate::IpcPayload::ListSetAside { from_run, limit }) =
        decode_payload::<crate::IpcPayload>(payload)
    else {
        return IpcResponse::BadRequest;
    };
    let (entries, more, total) =
        runtime.list_set_aside(from_run, vb_runtime::queries::clamp_set_aside_limit(limit));
    let waiting = runtime.waiting_count();
    IpcResponse::SetAside {
        entries: entries
            .into_iter()
            .map(|entry| crate::payloads::SetAsideEntry {
                run_id: entry.run,
                reason: entry.reason,
            })
            .collect(),
        waiting,
        total,
        more,
    }
}

pub fn handle_command_outcome(payload: &[u8], runtime: &Runtime) -> IpcResponse {
    let Ok(crate::IpcPayload::CommandOutcome { run_id, ticket }) =
        decode_payload::<crate::IpcPayload>(payload)
    else {
        return IpcResponse::BadRequest;
    };
    let outcome = match runtime.command_outcome(run_id, Some(ticket)) {
        vb_runtime::queries::CommandOutcome::Applied => crate::payloads::CommandOutcome::Applied,
        vb_runtime::queries::CommandOutcome::Dropped { reason } => {
            crate::payloads::CommandOutcome::Dropped { reason }
        }
        vb_runtime::queries::CommandOutcome::Queued => crate::payloads::CommandOutcome::Queued,
        vb_runtime::queries::CommandOutcome::Unknown => crate::payloads::CommandOutcome::Unknown,
    };
    IpcResponse::CommandOutcome { outcome }
}

pub fn handle_list_events_with_stats(payload: &[u8], runtime: &Runtime) -> IpcResponse {
    let Ok(crate::IpcPayload::ListEventsWithStats {
        run_id,
        from_sequence,
    }) = decode_payload::<crate::IpcPayload>(payload)
    else {
        return IpcResponse::BadRequest;
    };
    match runtime.numbered_events(run_id) {
        Ok(events) => {
            let response = typed_events_response(&events, from_sequence);
            let crate::server::IpcResponse::Events { events } = response else {
                return IpcResponse::RuntimeError {
                    message: String::from("unexpected events response"),
                };
            };
            IpcResponse::EventsWithStats {
                events,
                dropped: runtime.trace_dropped(),
            }
        }
        Err(e) => IpcResponse::RuntimeError {
            message: sanitize_runtime_error(&e),
        },
    }
}
