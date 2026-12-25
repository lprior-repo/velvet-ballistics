use crate::{
    JournalError, JournalEvent,
    codec::{decode_journal_event, validate_replayed_event},
    constants::{
        JOURNAL_KEY_BYTES, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES, PREFIX_RUN_EVENT,
    },
    headers::decode_scanned_header,
    journal::FjallJournal,
    keys::decode_storage_key,
    types::StorageKey,
};
use decision::classify_startup_run;
use fjall::Readable;
use std::num::NonZeroUsize;
use vb_core::RunId;

mod decision;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StartupRunDecision {
    Skip,
    Recover { live: bool },
}

/// Startup discovery bound, stated exactly.
///
/// Every row of every run is read and fully validated before the first visit. Only rows of
/// live runs are charged against the budget: a run is live when it was admitted and its newest
/// event is not terminal. A run that was never admitted (header-only, accept-only, or a leftover
/// probe) is skipped and never charged. A finished run is visited but not charged. Refusal
/// `RowLimitExceeded` means live rows exceed `max_rows`; `ByteLimitExceeded` means the encoded
/// bytes of live rows exceed `max_encoded_bytes`. Memory is O(1) in the number of runs: one run
/// group is held at a time, and no run list is retained.
#[derive(Debug, thiserror::Error)]
pub enum StartupDiscoveryError<E: std::error::Error + 'static> {
    #[error("invalid startup discovery limit")]
    InvalidLimit,
    #[error("startup discovery exceeds {limit} live rows")]
    RowLimitExceeded { limit: usize },
    #[error("startup discovery exceeds {limit} live encoded bytes")]
    ByteLimitExceeded { limit: usize },
    #[error("startup discovery allocation failed")]
    AllocationFailed,
    #[error("startup discovery storage failure: {0}")]
    Storage(#[source] JournalError),
    #[error("startup discovery visitor failure: {0}")]
    Visitor(#[source] E),
    #[error("startup discovery found admission without event rows for run {run:?}")]
    AdmissionWithoutEvents { run: RunId },
}

impl FjallJournal {
    pub fn try_for_each_startup_run_bounded<E, F>(
        &self,
        max_rows: NonZeroUsize,
        max_encoded_bytes: NonZeroUsize,
        visit: F,
    ) -> Result<(), StartupDiscoveryError<E>>
    where
        E: std::error::Error + 'static,
        F: FnMut(RunId) -> Result<(), E>,
    {
        self.try_for_each_startup_run_with_snapshot(
            max_rows,
            max_encoded_bytes,
            visit,
            || self.database.snapshot(),
            || Ok(()),
        )
    }

    fn try_for_each_startup_run_with_snapshot<E, F, S, H>(
        &self,
        max_rows: NonZeroUsize,
        max_encoded_bytes: NonZeroUsize,
        mut visit: F,
        mut make_snapshot: S,
        mut after_scan: H,
    ) -> Result<(), StartupDiscoveryError<E>>
    where
        E: std::error::Error + 'static,
        F: FnMut(RunId) -> Result<(), E>,
        S: FnMut() -> fjall::Snapshot,
        H: FnMut() -> Result<(), JournalError>,
    {
        let snapshot = make_snapshot();
        let mut live = LiveBudget::new(max_rows, max_encoded_bytes);
        self.for_each_run_group(&snapshot, |group| live.charge(group))?;
        after_scan().map_err(StartupDiscoveryError::Storage)?;
        self.for_each_run_group(&snapshot, |group| match decide(group)? {
            StartupRunDecision::Skip => Ok(()),
            StartupRunDecision::Recover { .. } => {
                visit(group.run).map_err(StartupDiscoveryError::Visitor)
            }
        })
    }

    /// Streams the header and event keyspaces of one snapshot in run order, presenting each run's
    /// rows as one group. Both keyspaces are sorted by run id, so no run list is buffered.
    fn for_each_run_group<E, F>(
        &self,
        snapshot: &fjall::Snapshot,
        mut on_group: F,
    ) -> Result<(), StartupDiscoveryError<E>>
    where
        E: std::error::Error + 'static,
        F: FnMut(RunGroup) -> Result<(), StartupDiscoveryError<E>>,
    {
        let mut headers = snapshot.iter(&self.run_header);
        let mut events = snapshot.iter(&self.events);
        let mut next_header =
            next_row(&mut headers, true).map_err(StartupDiscoveryError::Storage)?;
        let mut next_event =
            next_row(&mut events, false).map_err(StartupDiscoveryError::Storage)?;
        while let Some(run) = lowest_run(next_header, next_event) {
            let mut group = RunGroup::new(run);
            while let Some(row) = next_header.filter(|row| row.run == run) {
                group.absorb(row)?;
                next_header =
                    next_row(&mut headers, true).map_err(StartupDiscoveryError::Storage)?;
            }
            while let Some(row) = next_event.filter(|row| row.run == run) {
                group.absorb(row)?;
                next_event =
                    next_row(&mut events, false).map_err(StartupDiscoveryError::Storage)?;
            }
            on_group(group)?;
        }
        Ok(())
    }
}

/// Live-budget accounting. Only groups classified as live reach `charge`.
struct LiveBudget {
    max_rows: usize,
    max_bytes: usize,
    rows: usize,
    bytes: usize,
}

impl LiveBudget {
    fn new(max_rows: NonZeroUsize, max_bytes: NonZeroUsize) -> Self {
        Self {
            max_rows: max_rows.get(),
            max_bytes: max_bytes.get(),
            rows: 0,
            bytes: 0,
        }
    }

    fn charge<E: std::error::Error + 'static>(
        &mut self,
        group: RunGroup,
    ) -> Result<(), StartupDiscoveryError<E>> {
        if !matches!(decide(group)?, StartupRunDecision::Recover { live: true }) {
            return Ok(());
        }
        self.rows = self
            .rows
            .checked_add(group.rows)
            .ok_or(StartupDiscoveryError::InvalidLimit)?;
        if self.rows > self.max_rows {
            return Err(StartupDiscoveryError::RowLimitExceeded {
                limit: self.max_rows,
            });
        }
        self.bytes = self
            .bytes
            .checked_add(group.bytes)
            .filter(|total| *total <= self.max_bytes)
            .ok_or(StartupDiscoveryError::ByteLimitExceeded {
                limit: self.max_bytes,
            })?;
        Ok(())
    }
}

/// One run's rows across both keyspaces. Only counts and the newest event's state are kept.
#[derive(Debug, Clone, Copy)]
struct RunGroup {
    run: RunId,
    rows: usize,
    bytes: usize,
    has_events: bool,
    has_admission: bool,
    is_terminal: bool,
}

impl RunGroup {
    fn new(run: RunId) -> Self {
        Self {
            run,
            rows: 0,
            bytes: 0,
            has_events: false,
            has_admission: false,
            is_terminal: false,
        }
    }

    fn absorb<E: std::error::Error + 'static>(
        &mut self,
        row: Row,
    ) -> Result<(), StartupDiscoveryError<E>> {
        self.rows = self
            .rows
            .checked_add(1)
            .ok_or(StartupDiscoveryError::InvalidLimit)?;
        self.bytes = self
            .bytes
            .checked_add(row.bytes)
            .ok_or(StartupDiscoveryError::InvalidLimit)?;
        if let Some(event) = row.event {
            self.has_events = true;
            self.has_admission |= event.is_admission;
            // Rows of one run arrive in sequence order, so the last event is the newest.
            self.is_terminal = event.is_terminal;
        }
        Ok(())
    }
}

fn decide<E: std::error::Error + 'static>(
    group: RunGroup,
) -> Result<StartupRunDecision, StartupDiscoveryError<E>> {
    match classify_startup_run(group.has_events, group.has_admission, group.is_terminal) {
        Ok(None) => Ok(StartupRunDecision::Skip),
        Ok(Some(live)) => Ok(StartupRunDecision::Recover { live }),
        Err(()) => Err(refuse(group)),
    }
}

fn refuse<E: std::error::Error + 'static>(group: RunGroup) -> StartupDiscoveryError<E> {
    StartupDiscoveryError::AdmissionWithoutEvents { run: group.run }
}

#[derive(Debug, Clone, Copy)]
struct Row {
    run: RunId,
    bytes: usize,
    event: Option<EventFacts>,
}

#[derive(Debug, Clone, Copy)]
struct EventFacts {
    is_admission: bool,
    is_terminal: bool,
}

fn lowest_run(header: Option<Row>, event: Option<Row>) -> Option<RunId> {
    match (header, event) {
        (Some(h), Some(e)) => Some(h.run.min(e.run)),
        (Some(h), None) => Some(h.run),
        (None, Some(e)) => Some(e.run),
        (None, None) => None,
    }
}

fn next_row(iter: &mut fjall::Iter, is_header: bool) -> Result<Option<Row>, JournalError> {
    let Some(item) = iter.next() else {
        return Ok(None);
    };
    let (key, value) = item.into_inner().map_err(JournalError::from)?;
    let row = if is_header {
        Row {
            run: decode_scanned_header(key.as_ref(), value.as_ref())?.run,
            bytes: value.len(),
            event: None,
        }
    } else {
        let (run, event) = decode_discovery_event(key.as_ref(), value.as_ref())?;
        Row {
            run,
            bytes: value.len(),
            event: Some(event),
        }
    };
    Ok(Some(row))
}

fn decode_discovery_event(key: &[u8], value: &[u8]) -> Result<(RunId, EventFacts), JournalError> {
    let (run, seq) = match decode_storage_key(key) {
        Ok(StorageKey::RunEvent { run, seq }) => (run, seq),
        Ok(_) | Err(_) => {
            return Err(JournalError::MalformedKeyspaceRow {
                prefix: PREFIX_RUN_EVENT,
                expected_len: JOURNAL_KEY_BYTES,
                actual_len: key.len(),
            });
        }
    };
    let (envelope, event) =
        decode_journal_event(value, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES)?;
    if envelope.sequence != seq.get() || event.seq() != seq {
        return Err(JournalError::ReplayKeyMismatch {
            run,
            key_seq: seq.get(),
            payload_seq: event.seq().get(),
        });
    }
    validate_replayed_event(run, seq, &event)?;
    Ok((run, event_facts(&event)))
}

fn event_facts(event: &JournalEvent) -> EventFacts {
    EventFacts {
        is_admission: matches!(
            event,
            JournalEvent::RunAdmission { .. } | JournalEvent::RunAdmissionBudget { .. }
        ),
        // Mirrors `is_terminal_event` in recovery::replay::core::full::terminal.
        is_terminal: matches!(
            event,
            JournalEvent::RunFinished { .. }
                | JournalEvent::RunCancelled { .. }
                | JournalEvent::RunKilled { .. }
                | JournalEvent::RunFailedEvent { .. }
        ),
    }
}

#[cfg(test)]
#[path = "startup_discovery_tests.rs"]
mod tests;
