#![forbid(unsafe_code)]
//! Strict persist drop-reopen durability scenarios (vb-o9zht).
//!
//! Existing durability tests often assert same-handle visibility rather
//! than true drop/reopen strict persistence. This module adds a focused
//! drop-and-reopen scenario layer that explicitly closes the FjallJournal
//! handle, drops it, opens a fresh inspect-view handle, and verifies the
//! strictly committed events are still surfaced in correct sequence order.

use tempfile::TempDir;
use vb_core::{RunId, WorkflowDigest};
use vb_storage::EventSeq;
use vb_storage::ReadOnlyJournal;
use vb_storage::events::JournalEvent;
use vb_storage::journal::FjallJournal;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Strict-persist one run with N events, drop the writer handle, reopen
/// via a fresh inspect-view handle, and verify all N events are present
/// in dense ascending sequence order.
#[test]
fn strict_persist_drop_reopen_single_run_density() -> TestResult {
    let dir = TempDir::new()?;
    let run = RunId::new(0xAB);
    let event_count: u64 = 24;

    {
        let writer = FjallJournal::open(dir.path(), None)?;
        for i in 0..event_count {
            let event = JournalEvent::RunAccepted {
                run,
                seq: EventSeq::new(i),
                workflow: WorkflowDigest::from_bytes([0u8; 32]),
            };
            writer.append_strict(&event)?;
        }
        drop(writer);
    }

    let reader = ReadOnlyJournal::open_inspect_view(dir.path())?;
    let replayed = reader.events_for_run(run)?;
    assert_eq!(
        u64::try_from(replayed.len())?,
        event_count,
        "fresh handle must surface every strictly committed event"
    );
    for (index, event) in replayed.iter().enumerate() {
        assert_eq!(
            event.seq().get(),
            u64::try_from(index)?,
            "replay sequence must be dense and zero-indexed"
        );
    }

    Ok(())
}

/// Strict-persist multiple distinct runs, drop the writer, reopen via a
/// fresh inspect-view handle, and verify each run replays with the exact
/// event count committed for it. This guards against cross-run leakage in
/// the per-run index keyspace.
#[test]
fn strict_persist_drop_reopen_multiple_runs_isolated() -> TestResult {
    let dir = TempDir::new()?;
    let run_a = RunId::new(0xC0);
    let run_b = RunId::new(0xC1);
    let run_c = RunId::new(0xC2);
    let events_per_run: u64 = 6;

    {
        let writer = FjallJournal::open(dir.path(), None)?;
        for run in [run_a, run_b, run_c] {
            for i in 0..events_per_run {
                let event = JournalEvent::RunAccepted {
                    run,
                    seq: EventSeq::new(i),
                    workflow: WorkflowDigest::from_bytes([0u8; 32]),
                };
                writer.append_strict(&event)?;
            }
        }
        drop(writer);
    }

    let reader = ReadOnlyJournal::open_inspect_view(dir.path())?;
    for run in [run_a, run_b, run_c] {
        let replayed = reader.events_for_run(run)?;
        assert_eq!(
            u64::try_from(replayed.len())?,
            events_per_run,
            "fresh handle must surface every strictly committed event for {run:?}"
        );
    }

    Ok(())
}

/// Drop-reopen against repeated write/open cycles. This guards against
/// replay drift across multiple strict-commit + drop cycles within the
/// same keyspace path.
#[test]
fn strict_persist_drop_reopen_repeated_cycles() -> TestResult {
    let dir = TempDir::new()?;
    let run = RunId::new(0xDEAD_BEEF);
    let cycle_count: u32 = 4;
    let events_per_cycle: u64 = 8;

    let mut total_committed: u64 = 0;
    for _cycle in 0..cycle_count {
        {
            let writer = FjallJournal::open(dir.path(), None)?;
            for i in 0..events_per_cycle {
                let seq = total_committed
                    .checked_add(i)
                    .ok_or("event sequence overflow")?;
                let event = JournalEvent::RunAccepted {
                    run,
                    seq: EventSeq::new(seq),
                    workflow: WorkflowDigest::from_bytes([0u8; 32]),
                };
                writer.append_strict(&event)?;
            }
            drop(writer);
        }
        total_committed = total_committed
            .checked_add(events_per_cycle)
            .ok_or("committed event count overflow")?;
    }

    let reader = ReadOnlyJournal::open_inspect_view(dir.path())?;
    let replayed = reader.events_for_run(run)?;
    assert_eq!(
        u64::try_from(replayed.len())?,
        total_committed,
        "fresh handle after {cycle_count} cycles must replay every event"
    );
    for (index, event) in replayed.iter().enumerate() {
        assert_eq!(
            event.seq().get(),
            u64::try_from(index)?,
            "replay sequence must be dense across cycles"
        );
    }

    Ok(())
}
