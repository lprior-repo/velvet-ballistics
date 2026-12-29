use crate::{JournalError, journal::FjallJournal, keys::run_prefix_key};
use decision::{RowsVerdict, judge};
use fjall::Readable;
use std::num::NonZeroUsize;
use vb_core::{RunId, RuntimePolicy, WorkflowDigest};

mod decision;
mod rows;

pub(crate) use rows::terminal_update;
use rows::{Row, RowMeaning, event_row, lowest_run, next_header};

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
        while let Some(rows) = scan
            .next_run(limit)
            .map_err(StartupDiscoveryError::Storage)?
        {
            visit(rows.describe(limit)).map_err(StartupDiscoveryError::Visitor)?;
        }
        Ok(())
    }
}

/// How far behind the newest row the row that ends a run may stand: a failed run keeps
/// one checkpoint for an operator retry behind it.
const ENDING_DEPTH: usize = 2;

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

    fn next_run(&mut self, limit: RunLimit) -> Result<Option<RunRows>, JournalError> {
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
            self.read_history(run, &mut rows, limit)?;
            self.next_history = self.history_behind(run)?;
        }
        Ok(Some(rows))
    }

    fn read_history(
        &self,
        run: RunId,
        rows: &mut RunRows,
        limit: RunLimit,
    ) -> Result<(), JournalError> {
        let ending = self.ending(run)?;
        if ending == Ending::Over {
            rows.over = true;
            rows.admission = self.first_admission(run)?;
            return Ok(());
        }
        for item in self.view.prefix(self.events, run_prefix_key(run)?) {
            rows.absorb(event_row(item)?);
            // A stale tail must not introduce an unbounded fallback scan. Stop at
            // the first witness that this retry cannot fit the startup budget.
            if ending == Ending::Stale && !rows.fits(limit) {
                rows.over = false;
                break;
            }
        }
        Ok(())
    }

    /// Inspect the same two-row suffix used for a terminal plus retry checkpoint.
    /// A terminal cannot end a newer attempt immediately preceding it.
    fn ending(&self, run: RunId) -> Result<Ending, JournalError> {
        let newest = self.view.prefix(self.events, run_prefix_key(run)?).rev();
        let mut terminal = None;
        for item in newest.take(ENDING_DEPTH) {
            let Ok(RowMeaning::Event { over, attempt, .. }) = event_row(item)?.meaning else {
                break;
            };
            if let Some(ended) = terminal {
                if attempt > ended && over == Some(false) {
                    return Ok(Ending::Stale);
                }
                break;
            }
            match over {
                Some(true) => terminal = Some(attempt),
                Some(false) => break,
                None => continue,
            }
        }
        Ok(if terminal.is_some() {
            Ending::Over
        } else {
            Ending::Open
        })
    }
}

#[derive(Debug, Clone, Copy)]
struct RunLimit {
    rows: usize,
    encoded_bytes: usize,
}

#[derive(Debug, PartialEq, Eq)]
enum Ending {
    Open,
    Over,
    Stale,
}

/// One run's rows across both keyspaces: counts and the newest event's meaning.
#[derive(Debug)]
struct RunRows {
    run: RunId,
    rows: usize,
    encoded_bytes: usize,
    admission: Option<StartupAdmission>,
    over: bool,
    newest_attempt: u16,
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
            newest_attempt: 1,
            damage: None,
        }
    }

    fn absorb(&mut self, row: Row) {
        self.rows = self.rows.saturating_add(1);
        self.encoded_bytes = self.encoded_bytes.saturating_add(row.encoded_bytes);
        match row.meaning {
            Ok(RowMeaning::Header) => {}
            Ok(RowMeaning::Event {
                admission,
                over,
                attempt,
            }) => {
                self.admission = admission.or(self.admission);
                self.newest_attempt = self.newest_attempt.max(attempt);
                if over != Some(true) || attempt == self.newest_attempt {
                    self.over = over.unwrap_or(self.over);
                }
            }
            Err(error) => {
                self.damage.get_or_insert(error);
            }
        }
    }

    fn fits(&self, limit: RunLimit) -> bool {
        self.rows <= limit.rows && self.encoded_bytes <= limit.encoded_bytes
    }

    fn describe(self, limit: RunLimit) -> StartupRun {
        let verdict = judge(
            self.damage.is_some(),
            self.over,
            self.fits(limit),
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

#[cfg(test)]
#[path = "startup_discovery_tests.rs"]
mod tests;
