// DRIFT POLICY: This file MUST be regenerated from the following production
// `crates/vb_storage/src/journal/append.rs:1-92`
//   * crates/vb_storage/src/journal/append.rs:1-92
//   * crates/vb_storage/src/batch/commit.rs:1-20
//   * crates/vb_storage/src/error/mod.rs:19-204
//   1. `append.rs:1-3` `use crate::{error::JournalError, events::JournalEvent,
//   3. `batch/commit.rs:2-3` `use super::types::JournalWriteBatch; use
//   * source: crates/vb_storage/src/journal/append.rs:38-60
//   * source: crates/vb_storage/src/batch/commit.rs:5-19
//   * source: crates/vb_storage/src/error/mod.rs:19-204 (variants
//   `batch::WriteBatch` at `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/lib.rs:147`.
//   Source location: `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/batch/mod.rs:100-184`.
//   Supporting: `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/journal/writer.rs:203-234` maps
//   Production `strict()` (crates/vb_storage/src/batch/commit.rs:6-9)
// at `crates/vb_storage/src/edge_case_tests.rs:84` proving the
// assumption (the bug in a superseded artifact — that this
#![forbid(unsafe_code)]
#![allow(dead_code)]

use std::collections::HashSet;

use vstd::prelude::*;

verus! {

// Production: `crates/vb_storage/src/error/mod.rs:19-204`. The full enum
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecJournalError {
    // Mirror of `JournalError::InvalidEvent` at crates/vb_storage/src/error/mod.rs:106-107.
    // validation; `crates/vb_storage/src/journal/append/ops.rs:11-14`).
    InvalidEvent,
    // Mirror of `JournalError::KeyCapacity` at crates/vb_storage/src/error/mod.rs:26-27.
    // (`crates/vb_storage/src/keys/shape.rs:16-33`). Abstracted via `SpecJournalEvent.key_ok`.
    KeyCapacity,
    // crates/vb_storage/src/error/mod.rs:20-21. Returned by `append_strict` from TWO
    //   (a) `self.events.contains_key(key)?` at `crates/vb_storage/src/journal/append/ops.rs:20-24`
    //   (b) `batch.strict().commit()` at `crates/vb_storage/src/journal/append/ops.rs:26-29` (the
    Fjall,
    // crates/vb_storage/src/error/mod.rs:28-29. Returned by `append_strict` when the
    // (`crates/vb_storage/src/journal/append/ops.rs:20-24`). Can also be returned by
    // `batch.append_event` (guard 4, batch/append_event.rs:21-27)
    DuplicateEvent,
    // crates/vb_storage/src/error/mod.rs:30-31. Returned by `batch.append_event` guard 3
    DuplicateStagedKey,
    // limit }` at crates/vb_storage/src/error/mod.rs:38-39. Returned by
    JournalBatchBytesExceeded { attempted: u64, limit: u64 },
    // Mirror of `JournalError::BatchAborted` at crates/vb_storage/src/error/mod.rs:40-41.
    // Returned by `batch.strict().commit()` at commit.rs:12-12 when
    BatchAborted,
}

//   * `valid: bool`  — mirror of `event.is_valid()` (`crates/vb_storage/src/journal/append/ops.rs:11-14`).
//                       event.seq())` success (`crates/vb_storage/src/keys/shape.rs:16-33`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpecJournalEvent {
    pub valid: bool,
    pub key_ok: bool,
    pub key: u64,
}

pub struct SpecFjallJournal {
    pub events: HashSet<u64>,
}

impl SpecFjallJournal {
    pub fn new() -> Self {
        Self { events: HashSet::new() }
    }

    // `crates/vb_storage/src/journal/append/ops.rs:11-29`.
    // `batch.strict().commit()` (`crates/vb_storage/src/journal/append/ops.rs:28-29`). This is the standard
    // Body ordering mirrors production `crates/vb_storage/src/journal/append/ops.rs:11-29`.
    #[verifier::external]
    pub fn append_strict(&mut self, event: &SpecJournalEvent, commit_ok: bool) -> Result<
        (),
        SpecJournalError,
    > {
        // Mirror of `crates/vb_storage/src/journal/append/ops.rs:11-14`: validation gate.
        if !event.valid {
            return Err(SpecJournalError::InvalidEvent);
        }
        // Mirror of `crates/vb_storage/src/keys/shape.rs:16-33`: run_event_key construction.

        if !event.key_ok {
            return Err(SpecJournalError::KeyCapacity);
        }
        // Mirror of `crates/vb_storage/src/journal/append/ops.rs:19-25`: pre-check events.contains_key.

        if self.events.contains(&event.key) {
            return Err(SpecJournalError::DuplicateEvent);
        }
        // Mirror of `crates/vb_storage/src/journal/append/ops.rs:26-29`: batch().append_event(event)?
        // Mirror of `crates/vb_storage/src/journal/append/ops.rs:28-29`: batch.strict().commit()

        if !commit_ok {
            return Err(SpecJournalError::Fjall);
        }

        Ok(())
    }
}

}
