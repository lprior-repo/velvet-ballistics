use super::*;

#[test]
fn event_codes_distinguish_action_attempt_and_step() -> Result {
    let run = RunId::new(4);
    for (code, seq, step, action, attempt) in [
        (1, 0, 1, 1, 1),
        (2, 0, 2, 1, 1),
        (3, 0, 1, 2, 1),
        (5, 0, 1, 1, 2),
        (9, 1, 1, 1, 1),
        (16, 1, 2, 2, 2),
    ] {
        let expected = JournalEvent::ActionFailedEvent {
            run,
            seq: EventSeq::new(seq),
            step: StepIdx::new(step),
            action: ActionId::new(action),
            attempt,
        };
        let actual = event(run, code, 2)?;
        if actual != expected {
            return Err(format!("code {code} decoded to {actual:?}, expected {expected:?}").into());
        }
    }
    for code in [0, 2, 16, 17] {
        if event(run, code, 1).is_ok() {
            return Err(format!("accepted event {code} at width 1").into());
        }
    }
    Ok(())
}

fn mismatch(result: Result, diagnostic: &str) -> Result {
    let error = result
        .err()
        .ok_or("incorrect projection unexpectedly accepted")?;
    if !error.to_string().contains(diagnostic) {
        return Err(format!("expected {diagnostic:?}, got {error}").into());
    }
    Ok(())
}

#[test]
fn rejects_wrong_outcome_and_changed_neighbor() -> Result {
    let temp = tempfile::tempdir()?;
    let db = FjallJournal::open(temp.path(), None)?;
    transition(&db, RunId::new(1), [1, 1, 9, 1, 1, 2, 1, 9])?;
    mismatch(
        transition(&db, RunId::new(2), [1, 1, 9, 1, 1, 3, 1, 9]),
        "production outcome 2, TLC expected 3",
    )?;
    mismatch(
        transition(&db, RunId::new(3), [1, 1, 9, 1, 1, 2, 1, 11]),
        "post-state",
    )?;
    mismatch(
        transition(&db, RunId::new(4), [1, 0, 9, 1, 1, 2, 1, 9]),
        "invalid width, mode or history",
    )?;
    mismatch(
        transition(&db, RunId::new(5), [1, 1, 9, 2, 1, 2, 1, 9]),
        "invalid width, mode or history",
    )?;
    mismatch(
        transition(&db, RunId::new(6), [1, 1, 0, 0, 1, 2, 1, 0]),
        "production outcome 3, TLC expected 2",
    )?;
    transition(&db, RunId::new(7), [1, 0, 0, 0, 9, 4, 0, 0])?;
    mismatch(
        transition(&db, RunId::new(8), [1, 0, 0, 1, 9, 1, 0, 9]),
        "production outcome 4, TLC expected 1",
    )?;
    drop(db);
    temp.close()?;
    Ok(())
}

#[test]
fn rejects_truncated_noncanonical_or_duplicate_input() -> Result {
    let file = tempfile::NamedTempFile::new()?;
    let line = "1 0 0 0 1 1 1 0\n";
    for row in [
        "1 0 0 0 1 1 1",
        "1 0 0 0 1 1 1 0 1",
        "1 0 0 0 01 1 1 0",
        "1 0 0 0 +1 1 1 0",
    ] {
        if parse_row(row).is_ok() {
            return Err(format!("accepted noncanonical row {row}").into());
        }
    }
    std::fs::write(file.path(), line)?;
    mismatch(
        replay(file.path()),
        "expected 2672 RetryJournal transitions",
    )?;
    std::fs::write(file.path(), line.repeat(usize::try_from(CASES)?))?;
    mismatch(replay(file.path()), "unordered or repeated input at row 2")
}
