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

fn run_is_terminal(events: &[vb_storage::JournalEvent], attempt: u16) -> bool {
    use vb_storage::JournalEvent;
    for event in events.iter().rev() {
        match event {
            JournalEvent::RunResumed { .. } | JournalEvent::RunRetried { .. } => return false,
            JournalEvent::RunAnswered { .. } => return true,
            _ if event.attempt() == Some(attempt)
                && vb_storage::recovery::is_terminal_event(event) =>
            {
                return true;
            }
            _ => {}
        }
    }
    false
}

pub(crate) fn cmd_cancel(
    run_id: &str,
    db: &Path,
    reason: Option<String>,
    output: OutputFormat,
) -> ExitCode {
    let rid = match parse_run_id(run_id, output) {
        Ok(id) => id,
        Err(code) => return code,
    };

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
    if run_is_terminal(&events, attempt) {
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
