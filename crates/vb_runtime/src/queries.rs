//! Query data the IPC server answers from: the stored runs it set aside, the
//! bounded table of command outcomes, and the trace drop count.

use std::collections::VecDeque;

use vb_core::RunId;

/// The most command outcomes the table remembers. Further outcomes evict the
/// oldest one first, so memory never grows past this bound.
pub const OUTCOME_TABLE_LIMIT: usize = 1024;

/// The most set-aside runs the server remembers for `ListSetAside`.
pub const SET_ASIDE_LIMIT: usize = 4096;

/// Query state owned by one runtime instance.
#[derive(Debug, Default)]
pub struct RuntimeQueries {
    pub outcomes: OutcomeTable,
    pub set_aside: SetAsideStore,
}

impl RuntimeQueries {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

/// How a client's command ended, as the server saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandOutcome {
    /// The command reached its run and was carried out.
    Applied,
    /// The command was accepted for its run and then dropped.
    Dropped { reason: String },
    /// The command is queued for its run and has not run yet.
    Queued,
    /// Nothing is remembered under this run and ticket.
    Unknown,
}

/// The key a client asks about: a run and the ticket it was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OutcomeKey {
    pub run: RunId,
    pub ticket: Option<u64>,
}

/// A bounded ring of outcomes, oldest evicted first.
#[derive(Debug, Default)]
pub struct OutcomeTable {
    entries: VecDeque<(OutcomeKey, CommandOutcome)>,
}

impl OutcomeTable {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records an outcome, evicting the oldest when the table is full.
    pub fn record(&mut self, key: OutcomeKey, outcome: CommandOutcome) {
        while self.entries.len() >= OUTCOME_TABLE_LIMIT {
            if self.entries.pop_front().is_none() {
                return;
            }
        }
        self.entries.push_back((key, outcome));
    }

    #[must_use]
    pub fn lookup(&self, key: OutcomeKey) -> CommandOutcome {
        self.entries
            .iter()
            .rev()
            .find(|(stored, _)| *stored == key)
            .map_or(CommandOutcome::Unknown, |(_, outcome)| outcome.clone())
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// One stored run that the server did not take up, with its reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetAsideRecord {
    pub run: RunId,
    pub reason: String,
}

/// The bounded list of stored runs set aside at startup or while waiting.
#[derive(Debug, Default)]
pub struct SetAsideStore {
    entries: VecDeque<SetAsideRecord>,
    total: u64,
}

impl SetAsideStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, run: RunId, reason: String) {
        self.total = self.total.saturating_add(1);
        while self.entries.len() >= SET_ASIDE_LIMIT {
            if self.entries.pop_front().is_none() {
                return;
            }
        }
        self.entries.push_back(SetAsideRecord { run, reason });
    }

    /// Entries from `from_run` onward, at most `limit` of them, and whether
    /// more remain past the answer.
    pub fn page(&self, from_run: RunId, limit: u32) -> (Vec<SetAsideRecord>, bool) {
        let cap = usize::try_from(limit).unwrap_or(usize::MAX);
        let cap = cap.min(SET_ASIDE_LIMIT);
        let mut entries = Vec::with_capacity(cap.min(self.entries.len()));
        let mut more = false;
        for record in &self.entries {
            if record.run < from_run {
                continue;
            }
            if entries.len() >= cap {
                more = true;
                break;
            }
            entries.push(record.clone());
        }
        (entries, more)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[must_use]
    pub const fn total(&self) -> u64 {
        self.total
    }
}

/// What a client asks: from which run and how many.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetAsidePageRequest {
    pub from_run: RunId,
    pub limit: u32,
}

/// The most set-aside entries one answer may carry, no matter what `limit` says.
pub const MAX_SET_ASIDE_PAGE: u32 = 256;

/// Clamps a client's requested page size into the answer bound.
#[must_use]
pub const fn clamp_set_aside_limit(limit: u32) -> u32 {
    if limit > MAX_SET_ASIDE_PAGE {
        MAX_SET_ASIDE_PAGE
    } else {
        limit
    }
}
