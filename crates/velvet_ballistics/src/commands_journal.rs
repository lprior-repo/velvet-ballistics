#![forbid(unsafe_code)]

use vb_storage::JournalEvent;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TraceEntry {
    pub index: usize,
    pub event_type: &'static str,
    pub step: Option<u16>,
    pub status: Option<TraceStatus>,
    pub action: Option<u16>,
    pub seq: u64,
    pub extra_json: Vec<(&'static str, serde_json::Value)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TraceStatus {
    Pending,
    Active,
    WaitingAnswer,
    Cancelled,
    Completed,
    Failed,
}

impl TraceStatus {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Active => "active",
            Self::WaitingAnswer => "waiting_answer",
            Self::Cancelled => "cancelled",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct TraceFilters {
    pub(crate) step: Option<u16>,
    pub(crate) action: Option<u16>,
    pub(crate) status: Option<TraceStatus>,
    pub(crate) since_seq: Option<u64>,
    pub(crate) until_seq: Option<u64>,
    pub(crate) limit: Option<usize>,
}

pub(crate) fn build_trace(events: &[JournalEvent]) -> Vec<TraceEntry> {
    events
        .iter()
        .enumerate()
        .map(|(idx, event)| trace_one(idx, event))
        .collect()
}

pub(crate) fn filter_trace(entries: Vec<TraceEntry>, filters: TraceFilters) -> Vec<TraceEntry> {
    let filtered = entries
        .into_iter()
        .filter(|entry| trace_entry_matches_filters(entry, filters));
    match filters.limit {
        Some(limit) => filtered.take(limit).collect(),
        None => filtered.collect(),
    }
}

fn trace_entry_matches_filters(entry: &TraceEntry, filters: TraceFilters) -> bool {
    let step_matches = filters
        .step
        .is_none_or(|expected_step| entry.step == Some(expected_step));
    let action_matches = filters
        .action
        .is_none_or(|expected_action| entry.action == Some(expected_action));
    let status_matches = filters
        .status
        .is_none_or(|expected_status| entry.status == Some(expected_status));
    let since_seq_matches = filters
        .since_seq
        .is_none_or(|minimum_seq| entry.seq >= minimum_seq);
    let until_seq_matches = filters
        .until_seq
        .is_none_or(|maximum_seq| entry.seq <= maximum_seq);
    step_matches && action_matches && status_matches && since_seq_matches && until_seq_matches
}

mod actions;
mod gates;
mod runs;
mod steps;

impl TraceEntry {
    fn new(
        index: usize,
        event: &JournalEvent,
        event_type: &'static str,
        status: Option<TraceStatus>,
    ) -> Self {
        Self {
            index,
            event_type,
            status,
            step: None,
            action: None,
            seq: event.seq().get(),
            extra_json: Vec::new(),
        }
    }

    fn at_step(mut self, step: vb_core::StepIdx) -> Self {
        self.step = Some(step.get());
        self
    }

    fn for_action(mut self, action: vb_core::ActionId) -> Self {
        self.action = Some(action.get());
        self
    }

    fn field(mut self, name: &'static str, value: impl Into<serde_json::Value>) -> Self {
        self.extra_json.push((name, value.into()));
        self
    }
}

fn trace_one(index: usize, event: &JournalEvent) -> TraceEntry {
    runs::trace(index, event)
        .or_else(|| steps::trace(index, event))
        .or_else(|| actions::trace(index, event))
        .or_else(|| gates::trace(index, event))
        .unwrap_or_else(|| TraceEntry {
            index,
            event_type: "Unknown",
            step: None,
            status: None,
            action: None,
            seq: 0,
            extra_json: Vec::new(),
        })
}

#[derive(Debug, Clone)]
pub(crate) struct RetryAnalysis {
    pub failed_at_step: Option<u16>,
    pub last_successful_step: Option<u16>,
    pub can_retry: bool,
    pub reason: String,
}

/// The run attempt a row belongs to. An action row counts its own tries, and a
/// checkpoint names an attempt that has not started.
fn run_attempt(event: &JournalEvent) -> Option<u16> {
    match event {
        JournalEvent::ActionScheduled { .. }
        | JournalEvent::ActionCompletedEvent { .. }
        | JournalEvent::ActionFailedEvent { .. }
        | JournalEvent::RetryCheckpoint { .. } => None,
        _ => event.attempt(),
    }
}

/// The rows from the start of an attempt. Rows without an attempt of their own
/// belong to the one they stand in.
fn rows_of_attempt(events: &[JournalEvent], attempt: u16) -> &[JournalEvent] {
    let first = events
        .iter()
        .position(|event| run_attempt(event) == Some(attempt));
    match first {
        Some(first) if attempt > 1 => events.get(first..).unwrap_or_default(),
        _ => events,
    }
}

fn retry_progress(rows: &[JournalEvent]) -> (Option<u16>, Option<u16>) {
    rows.iter().fold(
        (None, None),
        |(last_successful, pending), event| match event {
            JournalEvent::StepStarted { step, .. } => (last_successful, Some(step.get())),
            JournalEvent::StepFailed { step, .. } => (last_successful, Some(step.get())),
            JournalEvent::ActionFailedEvent { step, .. } => (last_successful, Some(step.get())),
            JournalEvent::StepSucceeded { step, .. } => {
                let new_pending = if pending == Some(step.get()) {
                    None
                } else {
                    pending
                };
                (Some(step.get()), new_pending)
            }
            _ => (last_successful, pending),
        },
    )
}

pub(crate) fn analyze_retry(events: &[JournalEvent]) -> RetryAnalysis {
    let latest_attempt = events.iter().filter_map(run_attempt).max().unwrap_or(1);
    let (last_successful_step, pending_step) =
        retry_progress(rows_of_attempt(events, latest_attempt));
    let is_failed = events
        .iter()
        .rev()
        .find(|event| !matches!(event, JournalEvent::RetryCheckpoint { .. }))
        .is_some_and(|event| {
            matches!(event, JournalEvent::RunFailedEvent { attempt, .. } if *attempt == latest_attempt)
        });

    if !is_failed {
        return RetryAnalysis {
            failed_at_step: None,
            last_successful_step,
            can_retry: false,
            reason: "run did not fail (no retry needed)".into(),
        };
    }

    RetryAnalysis {
        failed_at_step: pending_step,
        last_successful_step,
        can_retry: true,
        reason: String::new(),
    }
}

#[cfg(test)]
#[path = "commands_journal/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "commands_journal/retry_analysis_tests.rs"]
mod retry_analysis_tests;

#[cfg(test)]
#[path = "commands_journal/bound_gate_trace_tests.rs"]
mod bound_gate_trace_tests;
