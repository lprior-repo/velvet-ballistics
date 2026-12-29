use super::*;

fn retry(journal: &FjallJournal, id: u64, terminal_attempt: u16) -> TestResult {
    build_live(journal, id, 0)?;
    for event in failed_with_checkpoint(id) {
        journal.append_strict(&event)?;
    }
    let run = RunId::new(id);
    journal.append_strict(&JournalEvent::RunRetried {
        run,
        seq: EventSeq::new(4),
        timestamp: vb_core::UtcTimestamp::UNIX_EPOCH,
    })?;
    journal.append_strict(&step(id, 5, 2))?;
    journal.append_strict(&JournalEvent::RunFinished {
        run,
        seq: EventSeq::new(6),
        result: SlotIdx::ZERO,
        attempt: terminal_attempt,
    })?;
    Ok(())
}

fn discover(
    journal: &FjallJournal,
    rows: usize,
    bytes: usize,
) -> Result<String, Box<dyn std::error::Error>> {
    let mut seen = String::new();
    journal.try_for_each_startup_run_bounded(
        NonZeroUsize::new(rows).ok_or("row limit")?,
        NonZeroUsize::new(bytes).ok_or("byte limit")?,
        |found| {
            seen.push(letter(&found.state));
            Ok::<(), JournalError>(())
        },
    )?;
    Ok(seen)
}

fn check_verdicts(actual: &str, expected: &str, context: &str) -> TestResult {
    if actual != expected {
        return Err(format!("{context}: expected {expected:?}, got {actual:?}").into());
    }
    Ok(())
}

#[test]
fn stale_finish_does_not_hide_a_live_retry() -> TestResult {
    let dir = tempfile::tempdir()?;
    {
        let journal = FjallJournal::open(dir.path(), None)?;
        retry(&journal, 1, 1)?;
        retry(&journal, 2, 2)?;
    }
    let journal = FjallJournal::open(dir.path(), None)?;
    let verdicts = discover(&journal, 8, BYTE_LIMIT)?;
    check_verdicts(&verdicts, "LO", "full budget")?;
    check_verdicts(
        &format!("TC|0|{verdicts}|K\n"),
        include_str!("../fixtures/startup_retry_tail.txt"),
        "TLC retry tail",
    )?;
    check_verdicts(&discover(&journal, 7, BYTE_LIMIT)?, "BO", "row limit")?;
    check_verdicts(&discover(&journal, 8, 1)?, "BO", "byte limit")
}
