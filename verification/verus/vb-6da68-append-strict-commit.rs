//      entry point at crates/vb_storage/src/journal/append/ops.rs:11-29) directly, with the Fjall
//   * source: crates/vb_storage/src/journal/append/ops.rs:11-29
//        --> crates/vb_storage/src/journal/append/ops.rs:2:5
//       Production `append.rs:1-3` has
//        --> crates/vb_storage/src/journal/append.rs:11:31
//   `append_strict` uses at crates/vb_storage/src/journal/append/ops.rs:20), the journal's events
//   `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/lib.rs:147` (`batch::WriteBatch as OwnedWriteBatch`).
// Source location: `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/batch/mod.rs:100-184`.
//   (1) `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/batch/mod.rs:106` — journal-writer acquisition,
//   (2) `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/batch/mod.rs:109-111` — poisoned-flag pre-check, AFTER
//   (3) `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/batch/mod.rs:115-122` — WAL write, now fallible
//   (4) `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/batch/mod.rs:124-131` — fsync failure path, AFTER the WAL
//   The memtable application loop is at `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/batch/mod.rs:149-162`:
//   `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/journal/writer.rs:203-234` `JournalWriter::persist` maps
//   (`crates/vb_storage/src/batch/commit.rs:6-8`) sets
//   * `crates/vb_storage/src/batch/commit.rs:6-8` `strict()` sets
//   * `crates/vb_storage/src/batch/commit.rs:12-19` `commit()` runs
//   * `crates/vb_storage/src/journal/append/ops.rs:20` `append_strict`
//     at crates/vb_storage/src/edge_case_tests.rs:68 (sibling workspace
use vstd::prelude::*;

verus! {

#[path = "extern_vb_6da68_append_strict.rs"]
mod production;

pub use production::{SpecFjallJournal, SpecJournalError, SpecJournalEvent};

//   * `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/batch/mod.rs:100-184`
//     `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/lib.rs:147`) has FOUR Err exits —
//   * `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/journal/writer.rs:203-234` maps `PersistMode::SyncAll` to
// at `crates/vb_storage/src/edge_case_tests.rs:68`.
pub open spec fn spec_fjall_commit_atomic_on_err(
    journal_before: SpecFjallJournal,
    journal_after: SpecFjallJournal,
) -> bool {
    journal_after.events@ == journal_before.events@
}

// Production: `crates/vb_storage/src/journal/append/ops.rs:11-29`.
//   Err(InvalidEvent)         append/ops.rs:12-14  !event.valid
//   Err(KeyCapacity)          append/ops.rs:19     !event.key_ok && event.valid
//   Err(Fjall)                append/ops.rs:20 OR  event.valid && event.key_ok &&
//   Err(DuplicateEvent)       append/ops.rs:20-25  event.valid && event.key_ok &&
//   Ok(())                    append/ops.rs:28      event.valid && event.key_ok
pub assume_specification[ production::SpecFjallJournal::append_strict ](
    journal: &mut SpecFjallJournal,
    event: &SpecJournalEvent,
    commit_ok: bool,
) -> (r: Result<(), SpecJournalError>)
    ensures
        match r {
            Err(SpecJournalError::InvalidEvent) => {
                &&& !event.valid
                &&& final(journal).events@ == old(journal).events@
            },
            Err(SpecJournalError::KeyCapacity) => {
                &&& !event.key_ok
                &&& event.valid
                &&& final(journal).events@ == old(journal).events@
            },
            Err(SpecJournalError::Fjall) => {
                // (append/ops.rs:20 contains_key returns Err) AND the
                // commit failure (append/ops.rs:28 commit returns Err).
                &&& event.valid
                &&& event.key_ok
                &&& !old(journal).events@.contains(event.key)
                &&& !commit_ok
                //   fjall 3.1.13 `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/batch/mod.rs:100-184`
                //   `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/lib.rs:147`) has four Err exits —
                //   crates/vb_storage/src/batch/commit.rs:6-8) maps to
                //   fsync via `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/fjall-3.1.13/src/journal/writer.rs:220-225`
                // at crates/vb_storage/src/edge_case_tests.rs:68.
                &&& spec_fjall_commit_atomic_on_err(*old(journal), *final(journal))
            },
            Err(SpecJournalError::DuplicateEvent) => {
                &&& event.valid
                &&& event.key_ok
                &&& old(journal).events@.contains(event.key)
                &&& final(journal).events@ == old(journal).events@
            },
            Ok(()) => {
                &&& event.valid
                &&& event.key_ok
                &&& !old(journal).events@.contains(event.key)
                &&& commit_ok
                &&& final(journal).events@ == old(journal).events@.insert(event.key)
            },
            Err(SpecJournalError::DuplicateStagedKey) => false,
            Err(SpecJournalError::JournalBatchBytesExceeded { .. }) => false,
            Err(SpecJournalError::BatchAborted) => false,
        },
;

pub exec fn append_strict_commit_failure_leaves_event_not_visible(
    journal: &mut SpecFjallJournal,
    event: &SpecJournalEvent,
) -> (r: Result<(), SpecJournalError>)
    requires
        event.valid,
        event.key_ok,
        !old(journal).events@.contains(event.key),
    ensures

        match r {
            Err(SpecJournalError::Fjall) => {
                &&& spec_fjall_commit_atomic_on_err(
                    *old(journal),
                    *final(journal),
                )
                &&& !final(journal).events@.contains(event.key)
            },
            _ => false,
        },
{
    journal.append_strict(event, false)
}

pub proof fn lemma_append_strict_retry_after_failure_is_idempotent(
    journal_before: SpecFjallJournal,
    journal_after_first: SpecFjallJournal,
    event: SpecJournalEvent,
)
    requires
        event.valid,
        event.key_ok,
        !journal_before.events@.contains(event.key),
        spec_fjall_commit_atomic_on_err(journal_before, journal_after_first),
    ensures

        !journal_after_first.events@.contains(event.key),
{
    assert(journal_after_first.events@ == journal_before.events@);
    assert(!journal_before.events@.contains(event.key));
}

pub exec fn append_strict_retry_after_failure_is_idempotent(
    journal: &mut SpecFjallJournal,
    event: &SpecJournalEvent,
) -> (r2: Result<(), SpecJournalError>)
    requires
        event.valid,
        event.key_ok,
        !old(journal).events@.contains(event.key),
    ensures

        r2.is_ok(),
{
    let r1 = journal.append_strict(event, false);
    assert(r1 == Err::<(), SpecJournalError>(SpecJournalError::Fjall)) by {};

    let ghost j_before = *old(journal);
    let ghost j_after_first = *journal;
    proof {
        lemma_append_strict_retry_after_failure_is_idempotent(j_before, j_after_first, *event);
    }

    let r2 = journal.append_strict(event, true);
    assert(r2.is_ok()) by {
        match r2 {
            Ok(()) => {},
            Err(SpecJournalError::InvalidEvent) => {
                assert(!event.valid);
            },
            Err(SpecJournalError::KeyCapacity) => {
                assert(!event.key_ok);
            },
            Err(SpecJournalError::Fjall) => {
            },
            Err(SpecJournalError::DuplicateEvent) => {
                assert(!j_after_first.events@.contains(event.key));
            },
            Err(SpecJournalError::DuplicateStagedKey) => {
                assert(false);
            },
            Err(SpecJournalError::JournalBatchBytesExceeded { .. }) => {
                assert(false);
            },
            Err(SpecJournalError::BatchAborted) => {
                assert(false);
            },
        }
    };
    r2
}

pub exec fn append_strict_failed_commit_returns_fjall_exactly(
    journal: &mut SpecFjallJournal,
    event: &SpecJournalEvent,
) -> (r: Result<(), SpecJournalError>)
    requires
        event.valid,
        event.key_ok,
        !old(journal).events@.contains(event.key),
    ensures
        r == Err::<(), SpecJournalError>(SpecJournalError::Fjall),
        spec_fjall_commit_atomic_on_err(*old(journal), *final(journal)),
        !final(journal).events@.contains(event.key),
{
    journal.append_strict(event, false)
}

pub proof fn lemma_append_strict_commit_failure_not_visible(
    journal_before: SpecFjallJournal,
    journal_after: SpecFjallJournal,
    event: SpecJournalEvent,
)
    requires

        event.valid,
        event.key_ok,
        !journal_before.events@.contains(event.key),
        spec_fjall_commit_atomic_on_err(journal_before, journal_after),
    ensures

        !journal_after.events@.contains(event.key),
{
    assert(journal_after.events@ == journal_before.events@);
    assert(!journal_before.events@.contains(event.key));
}

pub proof fn lemma_append_strict_retry_after_failure_is_ok(
    journal_before: SpecFjallJournal,
    journal_after_first: SpecFjallJournal,
    event: SpecJournalEvent,
)
    requires
        event.valid,
        event.key_ok,
        !journal_before.events@.contains(event.key),
        spec_fjall_commit_atomic_on_err(journal_before, journal_after_first),
    ensures

        !journal_after_first.events@.contains(event.key),
{
    assert(journal_after_first.events@ == journal_before.events@);
    assert(!journal_before.events@.contains(event.key));
}

}
