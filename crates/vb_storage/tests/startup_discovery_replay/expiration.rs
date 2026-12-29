//! Budget expiry is terminal. It grants no operator retry and therefore
//! appends no RetryCheckpoint. Start after the expiry decision, as in fail_expired.
use super::*;
use vb_core::ActionId;
use vb_storage::JournalEvent as E;

fn seed(j: &FjallJournal, attempt: u16, tries: u16) -> TestResult {
    let run = RunId::new(1);
    build_live(j, 1, 0)?;
    let mut n = 2_u64;
    if attempt == 2 {
        for row in failed_with_checkpoint(1) {
            j.append_strict(&row)?;
        }
        n = n.checked_add(2).ok_or("checkpoint sequence overflow")?;
    }
    j.append_strict(&step(1, n, attempt))?;
    let step = StepIdx::ZERO;
    let action = ActionId::new(1);
    for attempt in 1..=tries {
        n = n.checked_add(1).ok_or("action sequence overflow")?;
        j.append_strict(&E::ActionScheduled {
            run,
            seq: EventSeq::new(n),
            step,
            action,
            attempt,
        })?;
        if attempt < tries {
            n = n.checked_add(1).ok_or("action sequence overflow")?;
            j.append_strict(&E::ActionFailedEvent {
                run,
                seq: EventSeq::new(n),
                step,
                action,
                attempt,
            })?;
        }
    }
    Ok(())
}

fn restart(j: &FjallJournal, expected: char) -> TestResult {
    let mut seen = Vec::new();
    j.try_for_each_startup_run_bounded(
        NonZeroUsize::new(32).ok_or("rows")?,
        NonZeroUsize::new(BYTE_LIMIT).ok_or("bytes")?,
        |found| {
            seen.push((found.run, letter(&found.state)));
            Ok::<(), JournalError>(())
        },
    )?;
    let run = RunId::new(1);
    if seen != [(run, expected)] {
        return Err(format!("expected [({run:?}, {expected:?})], got {seen:?}").into());
    }
    if seen.first() == Some(&(run, 'L')) {
        let rows = j.events_for_run_full(run)?;
        let last = rows.last().ok_or("empty")?.seq().get();
        let seq = EventSeq::new(last.checked_add(1).ok_or("failure sequence overflow")?);
        j.append_strict(&E::RunFailedEvent {
            run,
            seq,
            attempt: vb_storage::recovery::run_attempt(&rows),
        })?;
    }
    Ok(())
}

#[test]
fn persisted_expiration_replays_tlc() -> TestResult {
    let rows = include_str!("../fixtures/startup_expiration.txt");
    let count = rows.lines().count();
    if count != 6 {
        return Err(format!("expected 6 expiration rows, got {count}").into());
    }
    for row in rows.lines() {
        let mut fields = row.split('|');
        let run = fields.next().ok_or("run")?.parse()?;
        let tries = fields.next().ok_or("tries")?.parse()?;
        let attempt = fields.next().ok_or("ending")?.parse()?;
        let dir = tempfile::tempdir()?;
        let open = || FjallJournal::open(dir.path(), None);
        seed(&open()?, run, tries)?;
        let mut expected = open()?.events_for_run_full(RunId::new(1))?;
        expected.push(E::RunFailedEvent {
            run: RunId::new(1),
            seq: EventSeq::new(expected.len().try_into()?),
            attempt,
        });
        for state in ['L', 'O'] {
            restart(&open()?, state)?;
            let actual = open()?.events_for_run_full(RunId::new(1))?;
            if actual != expected {
                return Err(format!("{row}: expected {expected:?}, got {actual:?}").into());
            }
        }
    }
    Ok(())
}
