use crate::{FjallJournal, OwnedWriterError as Error, OwnedWriterQuarantine as Reason};
use core::num::NonZeroU64;
use std::sync::{Arc, PoisonError, TryLockError};
use vb_core::RunId;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn open() -> TestResult<(tempfile::TempDir, Arc<FjallJournal>)> {
    let directory = tempfile::tempdir()?;
    let journal = Arc::new(FjallJournal::open(directory.path(), None)?);
    Ok((directory, journal))
}

fn refused(journal: &Arc<FjallJournal>, run: u64, capacity: usize) -> TestResult<Error> {
    journal
        .try_acquire_owned_writer(RunId::new(run), capacity)
        .err()
        .ok_or_else(|| "unexpected writer acquired".into())
}

#[test]
fn actual_public_acquisition_is_nonblocking_under_real_gate_contention() -> TestResult {
    let (_directory, journal) = open()?;
    let held = journal
        .owned_writers
        .gate
        .try_lock()
        .map_err(|_| "initial gate unavailable")?;
    check_assert_eq!(refused(&journal, 1, 1)?, Error::Contended);
    drop(held);
    let owner = journal.try_acquire_owned_writer(RunId::new(1), 1)?;
    check_assert_eq!(owner.generation(), 1);
    Ok(())
}

#[test]
fn uncertainty_publishes_in_store_even_while_drop_cannot_take_gate() -> TestResult {
    let (_directory, journal) = open()?;
    let owner = journal.try_acquire_owned_writer(RunId::new(1), 1)?;
    let held = journal
        .owned_writers
        .gate
        .try_lock()
        .map_err(|_| "gate unavailable")?;
    check_assert_eq!(
        owner.quarantine(Reason::IndeterminateCommit)?,
        Reason::IndeterminateCommit
    );
    drop(owner);
    drop(held);
    check_assert_eq!(
        refused(&journal, 1, 1)?,
        Error::Quarantined {
            run: RunId::new(1),
            reason: Reason::IndeterminateCommit,
        }
    );
    check_assert_eq!(refused(&journal, 2, 1)?, Error::Full { capacity: 1 });
    Ok(())
}

#[test]
fn healthy_drop_and_release_refusals_retain_the_existing_entry() -> TestResult {
    for explicit in [false, true] {
        let (_directory, journal) = open()?;
        let owner = journal.try_acquire_owned_writer(RunId::new(1), 1)?;
        let held = journal
            .owned_writers
            .gate
            .try_lock()
            .map_err(|_| "gate unavailable")?;
        if explicit {
            check_assert_eq!(owner.try_release(), Err(Error::Contended));
        } else {
            drop(owner);
        }
        drop(held);
        check_assert_eq!(refused(&journal, 1, 1)?, Error::Busy { run: RunId::new(1) });
        check_assert_eq!(refused(&journal, 2, 1)?, Error::Full { capacity: 1 });
    }
    Ok(())
}

#[test]
fn stale_and_double_release_cannot_free_the_replacement_owner() -> TestResult {
    let (_directory, journal) = open()?;
    let first = journal.try_acquire_owned_writer(RunId::new(3), 1)?;
    let original_key = first.key;
    first.try_release()?;
    let expected = Error::StaleOwnership { run: RunId::new(3) };
    check_assert_eq!(journal.owned_writers.release(original_key), Err(expected));
    let replacement = journal.try_acquire_owned_writer(RunId::new(3), 1)?;
    check_assert_eq!(replacement.generation(), 2);
    check_assert_eq!(journal.owned_writers.validate(original_key), Err(expected));
    check_assert_eq!(journal.owned_writers.release(original_key), Err(expected));
    journal.validate_owned_writer(&replacement)?;
    check_assert_eq!(refused(&journal, 3, 1)?, Error::Busy { run: RunId::new(3) });
    Ok(())
}

#[test]
fn actual_generation_boundary_exhaustion_remains_permanently_closed() -> TestResult {
    let (_directory, journal) = open()?;
    {
        let mut held = journal
            .owned_writers
            .gate
            .try_lock()
            .map_err(|_| "gate unavailable")?;
        held.last = Some(
            u64::MAX
                .checked_sub(1)
                .and_then(NonZeroU64::new)
                .ok_or("generation fixture unavailable")?,
        );
    }
    let last = journal.try_acquire_owned_writer(RunId::new(1), 1)?;
    check_assert_eq!(last.generation(), u64::MAX);
    last.try_release()?;
    check_assert_eq!(refused(&journal, 2, 1)?, Error::GenerationExhausted);
    check_assert_eq!(refused(&journal, 3, 1)?, Error::GenerationExhausted);
    Ok(())
}

#[test]
fn real_reservation_helper_classifies_capacity_overflow_as_allocation_refusal() {
    let result = super::super::table::reserve_entries(usize::MAX);
    assert_eq!(result.err(), Some(Error::AllocationRefused));
}

#[test]
fn actual_guard_poison_result_uses_the_real_public_api_classifier_without_unwind() -> TestResult {
    let (_directory, journal) = open()?;
    let held = journal
        .owned_writers
        .gate
        .try_lock()
        .map_err(|_| "gate unavailable")?;
    let input = Err(TryLockError::Poisoned(PoisonError::new(held)));
    check_assert_eq!(super::classify_lock(input).err(), Some(Error::Poisoned));
    let owner = journal.try_acquire_owned_writer(RunId::new(1), 1)?;
    journal.validate_owned_writer(&owner)?;
    Ok(())
}

#[path = "../../../../vb_runtime/src/runtime_tests/tlc_paths.rs"]
mod tlc_paths;

// WriterBoundary.tla: keep the original key to observe even a consumed lease.
struct Boundary {
    journal: Arc<FjallJournal>,
    lease: Option<crate::OwnedWriterLease>,
    key: Option<super::Key>,
    _dir: tempfile::TempDir,
}

fn boundary() -> TestResult<Boundary> {
    let (dir, journal) = open()?;
    journal
        .owned_writers
        .gate
        .try_lock()
        .map_err(|_| "gate unavailable")?
        .last = NonZeroU64::new(u64::MAX - 1);
    Ok(Boundary {
        journal,
        lease: None,
        key: None,
        _dir: dir,
    })
}

fn fault(reason: Reason) -> &'static str {
    match reason {
        Reason::IndeterminateCommit => "commit",
        Reason::OwnershipUncertain => "owner",
    }
}

fn outcome(result: Result<(), Error>) -> TestResult<&'static str> {
    Ok(match result {
        Ok(()) => "ok",
        Err(Error::Quarantined { run, reason }) if run == RunId::new(1) => fault(reason),
        Err(Error::StaleOwnership { run }) if run == RunId::new(1) => "stale",
        Err(Error::Busy { run }) if run == RunId::new(1) => "busy",
        Err(Error::Full { capacity: 1 }) => "full",
        Err(Error::CapacityMismatch {
            bound: 1,
            requested: 2,
        }) => "mismatch",
        Err(Error::Contended) => "contended",
        Err(Error::GenerationExhausted) => "exhausted",
        Err(error) => return Err(error.into()),
    })
}

impl Boundary {
    fn take_last(&mut self) -> TestResult<&'static str> {
        let lease = self.journal.try_acquire_owned_writer(RunId::new(1), 1)?;
        check_assert_eq!(lease.generation(), u64::MAX);
        self.journal.validate_owned_writer(&lease)?;
        self.key = Some(lease.key);
        self.lease = Some(lease);
        Ok("max")
    }

    fn with_handle(&mut self, op: &str) -> TestResult<&'static str> {
        let _guard = if matches!(op, "free" | "drop") {
            None
        } else {
            Some(
                self.journal
                    .owned_writers
                    .gate
                    .try_lock()
                    .map_err(|_| "gate unavailable")?,
            )
        };
        match op {
            "owner" | "commit" => {
                let reason = if op == "owner" {
                    Reason::OwnershipUncertain
                } else {
                    Reason::IndeterminateCommit
                };
                Ok(fault(
                    self.lease
                        .as_ref()
                        .ok_or("missing lease")?
                        .quarantine(reason)?,
                ))
            }
            "free" | "heldFree" => outcome(self.lease.take().ok_or("missing lease")?.try_release()),
            "drop" | "heldDrop" => {
                drop(self.lease.take().ok_or("missing lease")?);
                Ok("-")
            }
            _ => Err("unknown writer action".into()),
        }
    }
}

fn boundary_step(mut state: Boundary, op: &str) -> TestResult<(Boundary, String)> {
    let reply = match op {
        "take" => state.take_last()?,
        "same" => outcome(Err(refused(&state.journal, 1, 1)?))?,
        "other" => outcome(Err(refused(&state.journal, 2, 1)?))?,
        "resize" => outcome(Err(refused(&state.journal, 1, 2)?))?,
        _ => state.with_handle(op)?,
    };
    let key = state.key.ok_or("missing key")?;
    let slot = outcome(state.journal.owned_writers.validate(key))?;
    Ok((state, format!("{reply}|{slot}")))
}

#[test]
fn writer_boundary_replays_every_tlc_path() -> TestResult {
    let rows = include_str!("../../../tests/fixtures/writer_boundary.txt");
    check_assert_eq!(rows.lines().count(), 123);
    check_assert_eq!(tlc_paths::replay(rows, boundary, boundary_step)?, 84);
    Ok(())
}
