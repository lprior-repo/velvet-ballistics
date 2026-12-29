use crate::{
    JournalError, JournalEvent,
    codec::{decode_journal_event, validate_replayed_event},
    constants::{
        JOURNAL_KEY_BYTES, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES, PREFIX_RUN_EVENT,
    },
    headers::{decode_header_of, run_from_header_key},
    journal::FjallJournal,
    keys::{decode_storage_key, run_event_key, run_prefix_key},
    types::{EventSeq, StorageKey},
};
use decision::{RowsVerdict, judge};
use fjall::Readable;
use std::num::NonZeroUsize;
use vb_core::{RunId, RuntimePolicy, WorkflowDigest};

mod decision;

/// Why a startup scan ended before every stored run was visited.
///
/// A row that does not decode is not on this list: its key names a run, so it is
/// reported as [`StartupRunState::Damaged`] for that run alone.
#[derive(Debug, thiserror::Error)]
pub enum StartupDiscoveryError<E: std::error::Error + 'static> {
    #[error("startup discovery storage failure: {0}")]
    Storage(#[source] JournalError),
    #[error("startup discovery visitor failure: {0}")]
    Visitor(#[source] E),
}

/// One stored run, as its header row and event rows describe it.
#[derive(Debug)]
pub struct StartupRun {
    pub run: RunId,
    pub state: StartupRunState,
    /// What the run was admitted under, when its admission row decodes.
    pub admission: Option<StartupAdmission>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartupAdmission {
    pub artifact: WorkflowDigest,
    pub policy: RuntimePolicy,
}

#[derive(Debug)]
pub enum StartupRunState {
    /// At least one row does not decode. The first such error.
    Damaged(JournalError),
    /// The newest row that says so ends the run.
    Over,
    /// Not over, but larger than one run may be.
    TooLarge {
        rows: usize,
        encoded_bytes: usize,
    },
    NeverAdmitted,
    /// Admitted and unfinished.
    Live,
}

impl FjallJournal {
    /// Visits every run that has a header or event row once, in run order.
    ///
    /// The limits hold for one run at a time, never for a sum over runs, and
    /// memory is one row plus one summary. Of a run that is over only its ending and its
    /// admission are read, so its length costs nothing. The scan ends early only when a
    /// keyspace cannot be read, a key names no run, or the visitor fails.
    pub fn try_for_each_startup_run_bounded<E, F>(
        &self,
        max_rows_per_run: NonZeroUsize,
        max_encoded_bytes_per_run: NonZeroUsize,
        mut visit: F,
    ) -> Result<(), StartupDiscoveryError<E>>
    where
        E: std::error::Error + 'static,
        F: FnMut(StartupRun) -> Result<(), E>,
    {
        let limit = RunLimit {
            rows: max_rows_per_run.get(),
            encoded_bytes: max_encoded_bytes_per_run.get(),
        };
        let mut scan = RunScan::new(self).map_err(StartupDiscoveryError::Storage)?;
        while let Some(rows) = scan.next_run().map_err(StartupDiscoveryError::Storage)? {
            visit(rows.describe(limit)).map_err(StartupDiscoveryError::Visitor)?;
        }
        Ok(())
    }
}

/// How far behind the newest row the row that ends a run may stand: a failed run keeps
/// one checkpoint for an operator retry behind it.
const ENDING_DEPTH: usize = 2;

/// An admission batch starts its history, so an admission is among the first rows.
const ADMISSION_DEPTH: usize = 8;

/// The header and event keyspaces of one snapshot. Both are sorted by run id, so no run
/// list is buffered. Of a run that is over only the ends of its history are read.
struct RunScan<'j> {
    events: &'j fjall::Keyspace,
    view: fjall::Snapshot,
    headers: fjall::Iter,
    next_header: Option<Row>,
    next_history: Option<RunId>,
}

impl<'j> RunScan<'j> {
    fn new(journal: &'j FjallJournal) -> Result<Self, JournalError> {
        let view = journal.database.snapshot();
        let mut headers = view.iter(&journal.run_header);
        let first = view.iter(&journal.events).next();
        Ok(Self {
            next_header: next_header(&mut headers)?,
            next_history: first.map(event_row).transpose()?.map(|row| row.run),
            headers,
            view,
            events: &journal.events,
        })
    }

    fn next_run(&mut self) -> Result<Option<RunRows>, JournalError> {
        let header = self.next_header.as_ref().map(|row| row.run);
        let Some(run) = lowest_run(header, self.next_history) else {
            return Ok(None);
        };
        let mut rows = RunRows::new(run);
        while let Some(row) = self.next_header.take_if(|row| row.run == run) {
            rows.absorb(row);
            self.next_header = next_header(&mut self.headers)?;
        }
        if self.next_history == Some(run) {
            self.read_history(run, &mut rows)?;
            self.next_history = self.history_behind(run)?;
        }
        Ok(Some(rows))
    }

    fn read_history(&self, run: RunId, rows: &mut RunRows) -> Result<(), JournalError> {
        if self.is_over(run)? {
            rows.over = true;
            rows.admission = self.first_admission(run)?;
            return Ok(());
        }
        for item in self.view.prefix(self.events, run_prefix_key(run)?) {
            rows.absorb(event_row(item)?);
        }
        Ok(())
    }

    /// Whether the newest row that says so ends the run. A row that does not decode says
    /// nothing, and the whole history is read then.
    fn is_over(&self, run: RunId) -> Result<bool, JournalError> {
        let newest = self.view.prefix(self.events, run_prefix_key(run)?).rev();
        for item in newest.take(ENDING_DEPTH) {
            match event_row(item)?.meaning {
                Ok(RowMeaning::Event {
                    over: Some(over), ..
                }) => return Ok(over),
                Ok(_) => {}
                Err(_) => return Ok(false),
            }
        }
        Ok(false)
    }

    fn first_admission(&self, run: RunId) -> Result<Option<StartupAdmission>, JournalError> {
        let oldest = self.view.prefix(self.events, run_prefix_key(run)?);
        for item in oldest.take(ADMISSION_DEPTH) {
            if let Ok(RowMeaning::Event {
                admission: Some(admission),
                ..
            }) = event_row(item)?.meaning
            {
                return Ok(Some(admission));
            }
        }
        Ok(None)
    }

    fn history_behind(&self, run: RunId) -> Result<Option<RunId>, JournalError> {
        let Some(next) = run.get().checked_add(1).map(RunId::new) else {
            return Ok(None);
        };
        let start = run_event_key(next, EventSeq::ZERO)?;
        let first = self.view.range(self.events, start..).next();
        Ok(first.map(event_row).transpose()?.map(|row| row.run))
    }
}

#[derive(Debug, Clone, Copy)]
struct RunLimit {
    rows: usize,
    encoded_bytes: usize,
}

/// One run's rows across both keyspaces: counts and the newest event's meaning.
#[derive(Debug)]
struct RunRows {
    run: RunId,
    rows: usize,
    encoded_bytes: usize,
    admission: Option<StartupAdmission>,
    over: bool,
    damage: Option<JournalError>,
}

impl RunRows {
    fn new(run: RunId) -> Self {
        Self {
            run,
            rows: 0,
            encoded_bytes: 0,
            admission: None,
            over: false,
            damage: None,
        }
    }

    fn absorb(&mut self, row: Row) {
        self.rows = self.rows.saturating_add(1);
        self.encoded_bytes = self.encoded_bytes.saturating_add(row.encoded_bytes);
        match row.meaning {
            Ok(RowMeaning::Header) => {}
            Ok(RowMeaning::Event { admission, over }) => {
                self.admission = admission.or(self.admission);
                // Rows of one run arrive in sequence order, so the last event is the newest.
                self.over = over.unwrap_or(self.over);
            }
            Err(error) => {
                self.damage.get_or_insert(error);
            }
        }
    }

    fn describe(self, limit: RunLimit) -> StartupRun {
        let verdict = judge(
            self.damage.is_some(),
            self.over,
            self.rows <= limit.rows && self.encoded_bytes <= limit.encoded_bytes,
            self.admission.is_some(),
        );
        let state = match (verdict, self.damage) {
            (_, Some(error)) => StartupRunState::Damaged(error),
            (RowsVerdict::Over, None) => StartupRunState::Over,
            (RowsVerdict::Damaged | RowsVerdict::TooLarge, None) => StartupRunState::TooLarge {
                rows: self.rows,
                encoded_bytes: self.encoded_bytes,
            },
            (RowsVerdict::NeverAdmitted, None) => StartupRunState::NeverAdmitted,
            (RowsVerdict::Live, None) => StartupRunState::Live,
        };
        StartupRun {
            run: self.run,
            state,
            admission: self.admission,
        }
    }
}

/// A row whose key names a run, with what its value says or why it says nothing.
#[derive(Debug)]
struct Row {
    run: RunId,
    encoded_bytes: usize,
    meaning: Result<RowMeaning, JournalError>,
}

#[derive(Debug, Clone, Copy)]
enum RowMeaning {
    Header,
    Event {
        admission: Option<StartupAdmission>,
        /// Whether the run is over after this event; nothing when it does not say.
        over: Option<bool>,
    },
}

fn lowest_run(header: Option<RunId>, history: Option<RunId>) -> Option<RunId> {
    match (header, history) {
        (Some(header), Some(history)) => Some(header.min(history)),
        (one, other) => one.or(other),
    }
}

fn next_header(rows: &mut fjall::Iter) -> Result<Option<Row>, JournalError> {
    let Some(item) = rows.next() else {
        return Ok(None);
    };
    let (key, value) = item.into_inner()?;
    let run = run_from_header_key(key.as_ref())?;
    Ok(Some(Row {
        run,
        encoded_bytes: value.len(),
        meaning: decode_header_of(run, value.as_ref()).map(|_| RowMeaning::Header),
    }))
}

fn event_row(item: fjall::Guard) -> Result<Row, JournalError> {
    let (key, value) = item.into_inner()?;
    let Ok(StorageKey::RunEvent { run, seq }) = decode_storage_key(key.as_ref()) else {
        return Err(JournalError::MalformedKeyspaceRow {
            prefix: PREFIX_RUN_EVENT,
            expected_len: JOURNAL_KEY_BYTES,
            actual_len: key.len(),
        });
    };
    Ok(Row {
        run,
        encoded_bytes: value.len(),
        meaning: decode_event_of(run, seq, value.as_ref()),
    })
}

fn decode_event_of(run: RunId, seq: EventSeq, value: &[u8]) -> Result<RowMeaning, JournalError> {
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
    Ok(RowMeaning::Event {
        admission: admission_of(&event),
        over: terminal_update(&event),
    })
}

/// A retry checkpoint stores metadata without changing the preceding run state.
pub(crate) fn terminal_update(event: &JournalEvent) -> Option<bool> {
    (!matches!(event, JournalEvent::RetryCheckpoint { .. }))
        .then(|| crate::recovery::is_terminal_event(event))
}

fn admission_of(event: &JournalEvent) -> Option<StartupAdmission> {
    match event {
        JournalEvent::RunAdmission {
            artifact_digest,
            policy,
            ..
        }
        | JournalEvent::RunAdmissionBudget {
            artifact_digest,
            policy,
            ..
        } => Some(StartupAdmission {
            artifact: *artifact_digest,
            policy: *policy,
        }),
        _ => None,
    }
}

#[cfg(test)]
#[path = "startup_discovery_tests.rs"]
mod tests;
