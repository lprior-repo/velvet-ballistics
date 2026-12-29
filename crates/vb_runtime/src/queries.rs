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
    pub outcomes: SharedOutcomes,
    pub set_aside: SetAsideStore,
    pub(crate) waiting: u64,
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

#[path = "queries/shared.rs"]
mod shared;
pub use shared::SharedOutcomes;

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
        if let Some((_, current)) = self.entries.iter_mut().find(|(stored, _)| *stored == key) {
            *current = outcome;
            return;
        }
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
}

impl SetAsideStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, run: RunId, reason: String) {
        self.remove(run);
        while self.entries.len() >= SET_ASIDE_LIMIT {
            if self.entries.pop_front().is_none() {
                return;
            }
        }
        self.entries.push_back(SetAsideRecord { run, reason });
    }

    /// Removes a run that is no longer set aside, such as when a deferred run
    /// gets a place and recovery resumes it.
    pub fn remove(&mut self, run: RunId) {
        self.entries.retain(|record| record.run != run);
    }

    /// Entries from `from_run` onward, at most `limit` of them, and whether
    /// more remain past the answer.
    pub fn page(&self, from_run: RunId, limit: u32) -> (Vec<SetAsideRecord>, bool) {
        let cap = usize::try_from(limit).unwrap_or(usize::MAX);
        let cap = cap.min(SET_ASIDE_LIMIT);
        // Keep insertion order for eviction, but page in cursor order.
        let mut matching: Vec<_> = self.entries.iter().filter(|r| r.run >= from_run).collect();
        matching.sort_unstable_by_key(|r| r.run);
        let more = matching.len() > cap;
        let entries = matching.into_iter().take(cap).cloned().collect();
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
    pub fn total(&self) -> u64 {
        u64::try_from(self.entries.len()).unwrap_or(u64::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::{CommandOutcome, OutcomeKey, OutcomeTable, SET_ASIDE_LIMIT, SetAsideStore};
    use vb_core::RunId;

    #[test]
    fn outcomes_are_distinct_for_ticketed_commands_on_one_run() {
        let run = RunId::new(7);
        let mut table = OutcomeTable::new();
        table.record(
            OutcomeKey {
                run,
                ticket: Some(1),
            },
            CommandOutcome::Applied,
        );
        table.record(
            OutcomeKey {
                run,
                ticket: Some(2),
            },
            CommandOutcome::Dropped {
                reason: "ownership".to_owned(),
            },
        );

        assert_eq!(
            table.lookup(OutcomeKey {
                run,
                ticket: Some(1)
            }),
            CommandOutcome::Applied
        );
        assert_eq!(
            table.lookup(OutcomeKey {
                run,
                ticket: Some(2)
            }),
            CommandOutcome::Dropped {
                reason: "ownership".to_owned(),
            }
        );
        assert_eq!(
            table.lookup(OutcomeKey { run, ticket: None }),
            CommandOutcome::Unknown
        );
    }

    #[test]
    fn set_aside_count_tracks_current_entries_after_eviction() {
        let mut store = SetAsideStore::new();
        for id in 0..=SET_ASIDE_LIMIT {
            store.record(RunId::new(id as u64), format!("reason-{id}"));
        }

        assert_eq!(store.total(), SET_ASIDE_LIMIT as u64);
        assert_eq!(store.page(RunId::new(0), 1).0[0].run, RunId::new(1));
    }

    #[test]
    fn removing_a_deferred_run_updates_count_and_pages() {
        let mut store = SetAsideStore::new();
        store.record(RunId::new(10), "waiting".to_owned());
        store.record(RunId::new(20), "waiting".to_owned());

        store.remove(RunId::new(10));

        assert_eq!(store.total(), 1);
        let (entries, more) = store.page(RunId::new(0), 10);
        assert!(!more);
        assert_eq!(
            entries.iter().map(|entry| entry.run).collect::<Vec<_>>(),
            [RunId::new(20)]
        );
    }
}

/// What a client asks: from which run and how many.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetAsidePageRequest {
    pub from_run: RunId,
    pub limit: u32,
}

pub use crate::query_bounds::{MAX_SET_ASIDE_PAGE, clamp_set_aside_limit};

#[cfg(test)]
mod query_regressions {
    use super::*;

    #[test]
    fn completing_a_ticket_does_not_evict_an_unrelated_ticket()
    -> Result<(), std::num::TryFromIntError> {
        let mut table = OutcomeTable::new();
        let key = |ticket| OutcomeKey {
            run: RunId::new(7),
            ticket: Some(ticket),
        };
        for ticket in 0..u64::try_from(OUTCOME_TABLE_LIMIT)? {
            table.record(key(ticket), CommandOutcome::Queued);
        }
        table.record(key(1), CommandOutcome::Applied);
        assert_eq!(table.lookup(key(0)), CommandOutcome::Queued);
        assert_eq!(table.lookup(key(1)), CommandOutcome::Applied);
        table.record(key(u64::MAX), CommandOutcome::Queued);
        assert_eq!(table.lookup(key(0)), CommandOutcome::Unknown);
        assert_eq!(table.len(), OUTCOME_TABLE_LIMIT);
        Ok(())
    }

    #[test]
    fn cursor_pages_do_not_skip_out_of_order_runs() {
        let mut store = SetAsideStore::new();
        for id in [40, 30, 10] {
            store.record(RunId::new(id), id.to_string());
        }
        let (first, more) = store.page(RunId::new(0), 1);
        assert!(more);
        assert_eq!(first.first().map(|entry| entry.run), Some(RunId::new(10)));
        let (rest, more) = store.page(RunId::new(11), 2);
        assert!(!more);
        assert_eq!(
            rest.iter().map(|r| r.run.get()).collect::<Vec<_>>(),
            [30, 40]
        );
    }
}
