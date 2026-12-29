//! `specs/tla/WriterLease.tla`, path by path, through the public lease API.

use super::{OwnedWriterError as Error, OwnedWriterLease, OwnedWriterQuarantine};
use crate::FjallJournal;
use std::sync::Arc;
use vb_core::RunId;

#[path = "../../../vb_runtime/src/runtime_tests/tlc_paths.rs"]
mod tlc_paths;
use tlc_paths::{Check, replay};

const DOUBT: OwnedWriterQuarantine = OwnedWriterQuarantine::IndeterminateCommit;

struct Table {
    journal: Arc<FjallJournal>,
    held: [Option<OwnedWriterLease>; 3],
    _dir: tempfile::TempDir,
}

fn table() -> Check<Table> {
    let dir = tempfile::tempdir()?;
    Ok(Table {
        journal: Arc::new(FjallJournal::open(dir.path(), None)?),
        held: [None, None, None],
        _dir: dir,
    })
}

fn named(result: Result<(), Error>) -> Check<&'static str> {
    Ok(match result {
        Ok(()) => "Ok",
        Err(Error::Quarantined { .. }) => "Quarantined",
        Err(Error::Busy { .. }) => "Busy",
        Err(Error::Full { .. }) => "Full",
        Err(error) => return Err(error.into()),
    })
}

fn step(mut table: Table, op: &str) -> Check<(Table, String)> {
    let suffix = op.len().checked_sub(1).ok_or("empty writer operation")?;
    let (kind, number) = op.split_at_checked(suffix).ok_or("invalid writer suffix")?;
    let run = number.parse::<usize>()?;
    let index = run.checked_sub(1).ok_or("no such run")?;
    let slot = table.held.get_mut(index).ok_or("no such run")?;
    let lease = || "no lease to use";
    let reply = match kind {
        "take" => {
            let run = RunId::new(u64::try_from(run)?);
            named(
                table
                    .journal
                    .try_acquire_owned_writer(run, 2)
                    .map(|lease| *slot = Some(lease)),
            )?
        }
        "free" => named(slot.take().ok_or_else(lease)?.try_release())?,
        "drop" => {
            drop(slot.take().ok_or_else(lease)?);
            "-"
        }
        "doubt" => {
            check_assert_eq!(slot.as_ref().ok_or_else(lease)?.quarantine(DOUBT)?, DOUBT);
            "Ok"
        }
        _ => return Err("unknown operation".into()),
    };
    let mut shown = Vec::new();
    for lease in &table.held {
        shown.push(match lease {
            None => "-".to_owned(),
            Some(lease) => {
                let state = match table.journal.validate_owned_writer(lease) {
                    Ok(()) => "ok",
                    Err(Error::Quarantined { reason, .. }) if reason == DOUBT => "q",
                    Err(error) => return Err(error.into()),
                };
                format!("{}{state}", lease.generation())
            }
        });
    }
    let seen = format!("{reply}|{}", shown.join(" "));
    Ok((table, seen))
}

#[test]
fn writer_lease_replays_every_tlc_path() -> Check {
    let rows = include_str!("../../tests/fixtures/writer_lease.txt");
    check_assert_eq!(replay(rows, table, step)?, 306);
    Ok(())
}
