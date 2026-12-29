use crate::app_impl::prelude::*;
use crate::replay::write_locked_read_surface;

const HISTORY_FULL: &str = "history full: cannot redrive, use retry --from-start";

/// The failure row is zero-based, so its sequence is the number of rows held
/// before the failure. Journals do not store a cause: report only whether a
/// redrive fits under this server's limits, not why a different writer failed.
pub(crate) fn server_history_full(events: &[vb_storage::JournalEvent]) -> bool {
    let Some(vb_storage::JournalEvent::RunFailedEvent { seq, .. }) = events.last() else {
        return false;
    };
    !vb_runtime::shard::history_fits_drive(
        seq.get(),
        u64::from(crate::ipc_serve::SERVER_QUEUE_ROWS),
    )
}

pub(crate) fn cmd_inspect(run_id: &str, db: &std::path::Path, output: OutputFormat) -> ExitCode {
    let rid = match parse_run_id(run_id, output) {
        Ok(id) => id,
        Err(code) => return code,
    };

    if let Err(code) = check_journal_dir(db, output) {
        return code;
    }

    let journal = match vb_storage::FjallJournal::open(db, None) {
        Ok(j) => j,
        Err(vb_storage::JournalError::ProcessLockHeld { .. }) => {
            return write_locked_read_surface("inspect", run_id, output);
        }
        Err(error) => {
            report_storage_open_error(&error, db, output);
            return CliExitCode::StorageError.into();
        }
    };

    match journal.events_for_run(rid) {
        Ok(events) => {
            let events = vb_storage::recovery::current_attempt_events(&events);
            if events.is_empty() {
                if output != OutputFormat::Text {
                    json_error(
                        &serde_json::json!({
                            "success": false,
                            "run_id": run_id,
                            "status": "not_found",
                            "events": 0,
                            "error": format!("run {run_id}: no events found")
                        }),
                        output,
                    );
                } else {
                    errln!("run {run_id}: no events found");
                }
                return CliExitCode::ValidationFailed.into();
            } else {
                let state = vb_storage::derive_lifecycle_state_from_events(&events);
                let status = vb_storage::lifecycle_state_to_inspect_status(state);
                let full = server_history_full(&events);
                if output != OutputFormat::Text {
                    let mut report = serde_json::json!({
                        "run_id": run_id,
                        "status": status,
                        "events": events.len()
                    });
                    if let (true, Some(fields)) = (full, report.as_object_mut()) {
                        fields.insert("retry_withheld".into(), serde_json::json!(HISTORY_FULL));
                    }
                    emit_json_or_return!(&report, output);
                } else {
                    outln!("run {run_id}: status={status}, events={}", events.len());
                    if full {
                        outln!("{HISTORY_FULL}");
                    }
                    write_vb_kyyf_trace("inspect", run_id, events.len());
                }
            }
        }
        Err(e) => {
            let message = format!("error reading run {run_id}: {e}");
            if output != OutputFormat::Text {
                write_failure_message(&message, output, CliExitCode::StorageError);
            } else {
                errln!("{message}");
            }
            return CliExitCode::StorageError.into();
        }
    }

    ExitCode::SUCCESS
}

pub(crate) fn write_vb_kyyf_trace(command: &str, run_id: &str, events_len: usize) {
    outln!(
        "BDD-KYYF-002 command={command} run_id={run_id} evidence=.evidence/vb-kyyf/storage-replay-resume.md digest=normalized-replay events={events_len}"
    );
}

#[cfg(test)]
mod tests {
    use vb_storage::{EventSeq, JournalEvent};

    #[test]
    fn full_history_requires_a_terminal_failure_past_the_server_reserve() -> Result<(), String> {
        let run = vb_core::RunId::new(1);
        let failure = |seq| JournalEvent::RunFailedEvent {
            run,
            seq: EventSeq::new(seq),
            attempt: 1,
        };
        check_condition!(!super::server_history_full(&[failure(64_491)]));
        check_condition!(super::server_history_full(&[failure(64_492)]));
        let later = JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(64_493),
            step: vb_core::StepIdx::ZERO,
            attempt: 1,
        };
        check_condition!(!super::server_history_full(&[failure(64_492), later]));
        Ok(())
    }
}
