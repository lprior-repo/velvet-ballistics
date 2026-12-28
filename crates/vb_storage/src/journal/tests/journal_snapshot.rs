use super::*;
use crate::test_assertions::TestResult;

// TLC keys 1 and 2 denote the first and second flushed events (zero-based on disk).
fn snapshot(key: u8, payload: u8) -> RunSnapshot {
    RunSnapshot {
        run: RunId::new(17),
        seq: EventSeq::new(u64::from(key == 2)),
        workflow: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
        slots: vec![key, payload],
        taint: vec![payload],
    }
}

#[test]
fn journal_snapshot_replays_tlc_edges() -> TestResult {
    let rows = include_str!("../../../tests/fixtures/journal_snapshot.txt");
    check_assert_eq!(rows.lines().count(), 37);
    for row in rows.lines() {
        let fields = row.split('|').collect::<Vec<_>>();
        let &[a, b, key, p, x, y, refused] = fields.as_slice() else {
            return Err(row.into());
        };
        let (dir, journal) = temp_journal()?;
        let mut offered = snapshot(key.parse()?, p.parse()?);
        let run = offered.run;
        let events = [make_event(run, 0), make_step_started(run, 1, 0)];
        journal.append_strict_batch(&events)?;
        for (k, value) in [(1, a.parse()?), (2, b.parse()?)] {
            if value != 0 {
                journal.put_snapshot(&snapshot(k, value))?;
            }
        }
        if p == "3" {
            offered
                .slots
                .resize(usize::try_from(MAX_SNAPSHOT_BYTES)?, 0);
        }
        let result = journal.put_snapshot(&offered);
        if refused == "TRUE" {
            check_condition!(matches!(result, Err(JournalError::PayloadTooLarge { .. })));
        } else {
            result?;
        }
        let end = journal.synced_end();
        drop(journal);
        crate::lose_power(dir.path(), end)?;
        let reopened = FjallJournal::open(dir.path(), None)?;
        check_assert_eq!(reopened.events_for_run_full(run)?, events.to_vec());
        for (k, value) in [(1, x.parse()?), (2, y.parse()?)] {
            let expected = snapshot(k, value);
            check_assert_eq!(
                reopened.snapshot(run, expected.seq)?,
                (value != 0).then_some(expected),
                "{row}"
            );
        }
    }
    Ok(())
}
