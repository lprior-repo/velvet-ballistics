use std::path::Path;
use std::process::ExitCode;

use crate::app_impl::prelude::*;

enum CancelOutcome {
    NotFound,
    AlreadyTerminal,
    Cancelled,
}

fn format_cancel_output(
    run_id: &str,
    reason: Option<&str>,
    outcome: CancelOutcome,
    output: OutputFormat,
) -> ExitCode {
    let (status_field, status_msg) = match outcome {
        CancelOutcome::NotFound => ("idempotent_no_op", "not found (idempotent no-op)"),
        CancelOutcome::AlreadyTerminal => {
            ("already_terminal", "already terminal (idempotent no-op)")
        }
        CancelOutcome::Cancelled => ("cancelled", "cancelled"),
    };
    if output != OutputFormat::Text {
        emit_json_or_return!(
            &serde_json::json!({
                "success": true,
                "run_id": run_id,
                "status": status_field,
                "reason": reason,
                "detail": status_msg,
            }),
            output,
        );
        ExitCode::SUCCESS
    } else {
        match reason {
            Some(reason) => outln!("Run {run_id} {status_msg} (reason: {reason})"),
            None => outln!("Run {run_id} {status_msg}"),
        }
        ExitCode::SUCCESS
    }
}

pub(crate) fn cmd_cancel(
    run_id: &str,
    db: &Path,
    socket: Option<&Path>,
    reason: Option<String>,
    output: OutputFormat,
) -> ExitCode {
    let rid = match parse_run_id(run_id, output) {
        Ok(id) => id,
        Err(code) => return code,
    };
    if let Some(socket) = socket {
        return cancel_via_socket(rid, socket, output);
    }

    if let Err(code) = check_journal_dir(db, output) {
        return code;
    }

    let journal = match vb_storage::FjallJournal::open(db, None) {
        Ok(j) => j,
        Err(e) => {
            report_storage_open_error(&e, db, output);
            return CliExitCode::StorageError.into();
        }
    };

    let events = match journal.lifecycle_events(rid) {
        Ok(ev) => ev,
        Err(e) => {
            let message = format!("error reading run {run_id}: {e}");
            if output != OutputFormat::Text {
                write_failure_message(&message, output, CliExitCode::StorageError);
            } else {
                errln!("{message}");
            }
            return CliExitCode::StorageError.into();
        }
    };

    let Some(last) = events.last() else {
        return format_cancel_output(run_id, reason.as_deref(), CancelOutcome::NotFound, output);
    };

    let attempt = velvet_ballistics::lifecycle::current_attempt(&events);
    if velvet_ballistics::lifecycle::run_is_over(&events) {
        return format_cancel_output(
            run_id,
            reason.as_deref(),
            CancelOutcome::AlreadyTerminal,
            output,
        );
    }

    let cancel = vb_storage::JournalEvent::RunCancelled {
        run: rid,
        seq: vb_storage::EventSeq::new(last.seq().get().saturating_add(1)),
        attempt,
        reason,
    };
    if let Err(e) = journal.append_strict(&cancel) {
        if output != OutputFormat::Text {
            json_error(
                &serde_json::json!({
                    "success": false,
                    "error": format!("error writing cancel event: {e}")
                }),
                output,
            );
        } else {
            errln!("error writing cancel event: {e}");
        }
        return CliExitCode::StorageError.into();
    }

    let reason = match &cancel {
        vb_storage::JournalEvent::RunCancelled { reason, .. } => reason.as_deref(),
        _ => None,
    };
    format_cancel_output(run_id, reason, CancelOutcome::Cancelled, output)
}

fn cancel_via_socket(run_id: vb_core::RunId, socket: &Path, output: OutputFormat) -> ExitCode {
    let mut client = match IpcClient::connect(socket) {
        Ok(client) => client,
        Err(error) => {
            errln!(
                "error connecting to IPC server at {}: {error}",
                socket.display()
            );
            return CliExitCode::IpcError.into();
        }
    };
    if let Err(error) =
        client.send_command(IpcCommand::CancelRun, 0, &IpcPayload::CancelRun { run_id })
    {
        errln!("error sending cancel: {error}");
        return CliExitCode::IpcError.into();
    }
    match client.recv_response(vb_ipc::MaxPayloadBytes::DEFAULT) {
        Ok((_, vb_ipc::server::IpcResponse::AcceptedRun { run_id: accepted }))
            if accepted == run_id.get() =>
        {
            format_cancel_output(
                &run_id.get().to_string(),
                None,
                CancelOutcome::Cancelled,
                output,
            )
        }
        Ok((_, response)) => {
            errln!("cancel rejected: {response:?}");
            CliExitCode::RuntimeFailed.into()
        }
        Err(error) => {
            errln!("error receiving cancel response: {error}");
            CliExitCode::IpcError.into()
        }
    }
}

enum KillOutcome {
    NotFound,
    AlreadyTerminal,
    Killed,
}

fn format_kill_output(run_id: &str, outcome: KillOutcome, output: OutputFormat) -> ExitCode {
    let (status, detail) = match outcome {
        KillOutcome::NotFound => ("idempotent_no_op", "not found (idempotent no-op)"),
        KillOutcome::AlreadyTerminal => ("already_terminal", "already terminal (idempotent no-op)"),
        KillOutcome::Killed => ("killed", "killed"),
    };
    if output != OutputFormat::Text {
        emit_json_or_return!(
            &serde_json::json!({"success": true, "run_id": run_id, "status": status, "detail": detail}),
            output,
        );
        ExitCode::SUCCESS
    } else {
        outln!("Run {run_id} {detail}");
        ExitCode::SUCCESS
    }
}

pub(crate) fn cmd_kill(run_id: &str, db: &Path, output: OutputFormat) -> ExitCode {
    let rid = match parse_run_id(run_id, output) {
        Ok(id) => id,
        Err(code) => return code,
    };
    if let Err(code) = check_journal_dir(db, output) {
        return code;
    }
    let journal = match vb_storage::FjallJournal::open(db, None) {
        Ok(journal) => journal,
        Err(error) => {
            report_storage_open_error(&error, db, output);
            return CliExitCode::StorageError.into();
        }
    };
    let events = match journal.lifecycle_events(rid) {
        Ok(events) => events,
        Err(error) => {
            let message = format!("error reading run {run_id}: {error}");
            if output == OutputFormat::Text {
                errln!("{message}");
            } else {
                write_failure_message(&message, output, CliExitCode::StorageError);
            }
            return CliExitCode::StorageError.into();
        }
    };
    let Some(last) = events.last() else {
        return format_kill_output(run_id, KillOutcome::NotFound, output);
    };
    if velvet_ballistics::lifecycle::run_is_over(&events) {
        return format_kill_output(run_id, KillOutcome::AlreadyTerminal, output);
    }
    let event = vb_storage::JournalEvent::RunKilled {
        run: rid,
        seq: vb_storage::EventSeq::new(last.seq().get().saturating_add(1)),
        attempt: velvet_ballistics::lifecycle::current_attempt(&events),
    };
    if let Err(error) = journal.append_strict(&event) {
        let message = format!("error writing kill event: {error}");
        if output == OutputFormat::Text {
            errln!("{message}");
        } else {
            write_failure_message(&message, output, CliExitCode::StorageError);
        }
        return CliExitCode::StorageError.into();
    }
    format_kill_output(run_id, KillOutcome::Killed, output)
}
