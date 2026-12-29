use super::{EventSeq, FjallJournal, Retry, RuntimePolicy};
use crate::app_impl::prelude::*;
use vb_storage::JournalEvent;

impl Retry<'_> {
    pub(super) fn history(&self, journal: &FjallJournal) -> Result<Vec<JournalEvent>, ExitCode> {
        let run_id = self.run_id;
        let events = journal.events_for_run(self.run).map_err(|error| {
            let message = format!("error reading run {run_id}: {error}");
            self.storage_error(&message, &message)
        })?;
        if events.is_empty() {
            return Err(self.storage_error(
                &format!("run {run_id}: no events found"),
                &format!("run {run_id} not found"),
            ));
        }
        Ok(events)
    }

    fn storage_error(&self, text: &str, message: &str) -> ExitCode {
        if self.output == OutputFormat::Text {
            errln!("{text}");
        } else {
            json_error(
                &serde_json::json!({"success": false, "error": message}),
                self.output,
            );
        }
        CliExitCode::StorageError.into()
    }

    pub(super) fn failed_step(
        &self,
        events: &[JournalEvent],
        requested: Option<u16>,
    ) -> Result<u16, ExitCode> {
        if crate::inspect::server_history_full(events) {
            return Err(self.refuse_redrive("history full"));
        }
        let analysis = commands_journal::analyze_retry(events);
        if !analysis.can_retry {
            let state = match events.last() {
                Some(JournalEvent::RunFinished { .. }) => "completed",
                Some(JournalEvent::RunCancelled { .. }) => "cancelled",
                Some(JournalEvent::RunKilled { .. }) => "killed",
                _ => "live",
            };
            return Err(self.refuse_redrive(&format!("{state}: {}", analysis.reason)));
        }
        let observed = analysis
            .failed_at_step
            .ok_or_else(|| self.missing_step(requested))?;
        let step = requested.unwrap_or(observed);
        if observed != step {
            return Err(self.stale_step(observed, step, analysis.last_successful_step));
        }
        Ok(step)
    }

    fn refuse_redrive(&self, reason: &str) -> ExitCode {
        let message = format!("run {}: {reason}; use retry --from-start", self.run_id);
        if self.output == OutputFormat::Text {
            errln!("{message}");
        } else {
            json_error(
                &serde_json::json!({"success": false, "error": message}),
                self.output,
            );
        }
        CliExitCode::LifecycleError.into()
    }

    fn missing_step(&self, requested: Option<u16>) -> ExitCode {
        let message = format!(
            "run {} failed but no observed failed step; use retry --from-start",
            self.run_id
        );
        if self.output == OutputFormat::Text {
            errln!("{message}");
        } else {
            json_error(
                &serde_json::json!({
                    "success": false,
                    "error": message,
                    "observed_failed_step": Option::<u16>::None,
                    "requested_step": requested
                }),
                self.output,
            );
        }
        CliExitCode::LifecycleError.into()
    }

    fn stale_step(&self, observed: u16, requested: u16, last: Option<u16>) -> ExitCode {
        let message = format!(
            "run {} failed at observed step {observed}; requested step {requested} is stale",
            self.run_id
        );
        if self.output == OutputFormat::Text {
            errln!("{message}");
        } else {
            json_error(
                &serde_json::json!({
                    "success": false,
                    "error": message,
                    "observed_failed_step": observed,
                    "last_successful_step": last,
                    "requested_step": requested
                }),
                self.output,
            );
        }
        CliExitCode::LifecycleError.into()
    }

    pub(super) fn next_seq(&self, events: &[JournalEvent]) -> Result<EventSeq, ExitCode> {
        let Some(last) = events.last() else {
            return Ok(EventSeq::ZERO);
        };
        last.seq()
            .get()
            .checked_add(1)
            .map(EventSeq::new)
            .ok_or_else(|| {
                self.storage_error(
                    &format!("run {}: journal sequence overflow", self.run_id),
                    &format!("run {} journal sequence overflow", self.run_id),
                )
            })
    }
}

pub(super) fn policy(events: &[JournalEvent]) -> RuntimePolicy {
    events
        .iter()
        .find_map(|event| match event {
            JournalEvent::RunAdmission { policy, .. }
            | JournalEvent::RunAdmissionBudget { policy, .. } => Some(*policy),
            _ => None,
        })
        .unwrap_or(RuntimePolicy::Strict)
}
