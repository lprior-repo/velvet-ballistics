#![forbid(unsafe_code)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;
#[path = "support/journal_guard.rs"]
mod journal_guard;

use std::{
    path::Path,
    process::{Command, Output},
};
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

type Check = Result<(), Box<dyn std::error::Error>>;

fn read(db: &Path, command: &str, emit: &str) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .args([command, "101", "--emit", emit, "--db"])
        .arg(db)
        .output()
}

#[test]
fn locked_reads_fail_until_writer_releases_journal() -> Check {
    let _guard = journal_guard::acquire()?;
    let dir = tempfile::tempdir()?;
    let writer = FjallJournal::open(dir.path(), None)?;
    writer.append_strict(&JournalEvent::RunAccepted {
        run: vb_core::RunId::new(101),
        seq: EventSeq::ZERO,
        workflow: vb_core::WorkflowDigest::from_bytes([1; 32]),
    })?;
    let commands = ["inspect", "events", "replay"];
    for command in commands {
        for emit in ["text", "yaml", "postcard"] {
            let out = read(dir.path(), command, emit)?;
            check_assert_eq!(out.status.code(), Some(2), "{command}: {out:?}");
            let message = String::from_utf8_lossy(&out.stdout);
            let marker = if emit == "text" {
                "active writer"
            } else {
                "writer_lock_held"
            };
            check_condition!(message.contains(marker), "{command}: {out:?}");
        }
    }
    drop(writer);
    for command in commands {
        let out = read(dir.path(), command, "text")?;
        check_condition!(out.status.success(), "{command}: {out:?}");
        check_condition!(String::from_utf8(out.stdout)?.contains("101"));
    }
    Ok(())
}

#[test]
fn ai_context_never_initializes_a_missing_store() -> Check {
    let _guard = journal_guard::acquire()?;
    let dir = tempfile::tempdir()?;
    let absent = dir.path().join("absent");
    for emit in ["text", "yaml", "postcard"] {
        let missing = read(&absent, "ai-context", emit)?;
        check_assert_eq!(missing.status.code(), Some(5), "{missing:?}");
        check_condition!(!absent.try_exists()?);
        let empty = read(dir.path(), "ai-context", emit)?;
        let entries = std::fs::read_dir(dir.path())?.collect::<Result<Vec<_>, _>>()?;
        check_condition!(entries.is_empty(), "created {entries:?}");
        check_assert_eq!(empty.status.code(), Some(2), "{empty:?}");
        check_condition!(String::from_utf8_lossy(&empty.stderr).contains("RUN_NOT_FOUND"));
    }
    Ok(())
}

#[test]
fn ai_context_reads_an_initialized_store() -> Check {
    let _guard = journal_guard::acquire()?;
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    journal.append_strict(&JournalEvent::RunAccepted {
        run: vb_core::RunId::new(101),
        seq: EventSeq::ZERO,
        workflow: vb_core::WorkflowDigest::from_bytes([1; 32]),
    })?;
    drop(journal);
    let out = read(dir.path(), "ai-context", "yaml")?;
    check_condition!(out.status.success(), "{out:?}");
    check_condition!(String::from_utf8(out.stdout)?.contains("journal_event_trail"));
    Ok(())
}
