use super::retain_resume_failure;
use std::sync::Arc;
use vb_runtime::runtime::{RuntimePendingBoundarySnapshot, ShutdownReport};
use vb_storage::FjallJournal;

fn unexpected_shutdown(
    pending: &RuntimePendingBoundarySnapshot,
    report: &ShutdownReport,
    completed: bool,
) -> bool {
    let remaining = report.remaining();
    report.commands_drained() != 0
        || remaining.command_queue_depth() != 0
        || remaining.active_run_count() != pending.active_run_count()
        || remaining.pending_ask_count() != pending.pending_ask_count()
        || remaining.pending_action_count() != pending.pending_action_count()
        || remaining.pending_timer_count() != pending.pending_timer_count()
        || (completed
            && (remaining.active_run_count() != 0
                || remaining.pending_ask_count() != 0
                || remaining.pending_action_count() != 0
                || remaining.pending_timer_count() != 0))
        || (remaining.pending_ask_count() == 1 && remaining.active_run_count() != 1)
}

pub(super) fn close_journal(journal: Arc<FjallJournal>, failure: &mut Option<String>) {
    match Arc::try_unwrap(journal) {
        Ok(mut owned) => {
            if let Err(error) = owned.close() {
                retain_resume_failure(failure, format!("journal close: {error}"));
            }
            drop(owned);
        }
        Err(shared) => {
            retain_resume_failure(failure, "journal owner survived runtime shutdown".into());
            drop(shared);
        }
    }
}

pub(super) fn shutdown(
    runtime: &mut vb_runtime::runtime::Runtime,
    completed: bool,
    failure: &mut Option<String>,
) {
    let pending = runtime.pending_boundary_snapshot(1);
    if pending.command_queue_depth() != 0 {
        retain_resume_failure(
            failure,
            "queued commands remain; shutdown was not driven".into(),
        );
    } else {
        match runtime.shutdown_graceful() {
            Ok(report) => {
                if unexpected_shutdown(&pending, &report, completed) {
                    retain_resume_failure(
                        failure,
                        format!("unexpected shutdown report: {report:?}"),
                    );
                }
            }
            Err(error) => retain_resume_failure(failure, format!("shutdown: {error:?}")),
        }
    }
}
