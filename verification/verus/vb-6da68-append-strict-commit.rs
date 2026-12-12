use vstd::prelude::*;

verus! {

#[path = "extern_vb_6da68_append_strict.rs"]
mod production;

pub use production::{SpecFjallJournal, SpecJournalError, SpecJournalEvent};

pub open spec fn spec_fjall_commit_atomic_on_err(
    journal_before: SpecFjallJournal,
    journal_after: SpecFjallJournal,
) -> bool {
    journal_after.events@ == journal_before.events@
}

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
                &&& event.valid
                &&& event.key_ok
                &&& !old(journal).events@.contains(event.key)
                &&& !commit_ok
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
