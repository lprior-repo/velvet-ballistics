#![forbid(unsafe_code)]

//! Readers of the rows of one run. Each sees every row once and in order and keeps what it
//! needs, so that a reading can stop behind any row, be stored, and go on.

use vb_storage::JournalEvent;

mod accounting;
mod admission;
mod collect;
mod ending;
mod gates;
mod identity;

pub(crate) use accounting::{ActionAttempts, HighestToken, IssuedActions, JournalBytes, RunTenant};
pub(crate) use admission::AdmissionRows;
pub(crate) use collect::CollectRows;
pub(crate) use ending::{NewestStart, RunEnding};
pub(crate) use gates::{BoundGateRows, GateRows};
pub(crate) use identity::RowsRead;

pub(crate) trait RowReader {
    fn push(&mut self, row: &JournalEvent);
}

pub(crate) fn read<R: RowReader>(mut reader: R, rows: &[JournalEvent]) -> R {
    for row in rows {
        reader.push(row);
    }
    reader
}

/// A reading that ends at the first row it refuses. What it said there stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Checked<S, E>(Result<S, E>);

impl<S: Default, E> Default for Checked<S, E> {
    fn default() -> Self {
        Self(Ok(S::default()))
    }
}

impl<S, E: Clone> Checked<S, E> {
    pub(crate) const fn holding(state: S) -> Self {
        Self(Ok(state))
    }

    pub(crate) fn apply(&mut self, row: impl FnOnce(&mut S) -> Result<(), E>) {
        if let Ok(state) = &mut self.0
            && let Err(refusal) = row(state)
        {
            self.0 = Err(refusal);
        }
    }

    pub(crate) fn state(&self) -> Result<&S, E> {
        self.0.as_ref().map_err(Clone::clone)
    }
}
