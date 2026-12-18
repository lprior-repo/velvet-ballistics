use super::*;
use std::collections::BTreeSet;

fn check_replay(run: &Replay, again: &Replay, wrapped: &Replay) {
    assert_eq!(run, again);
    assert_eq!(run, wrapped);
    let events: Vec<_> = run.trace.iter().map(|row| row.event).collect();
    assert_eq!(
        events.get(4..),
        Some([Event::Deliver, Event::Retry, Event::Deliver].as_slice())
    );
    let tied: BTreeSet<_> = events.into_iter().take(4).collect();
    assert_eq!(
        tied,
        BTreeSet::from([
            Event::Submit(Outcome::Cancel),
            Event::Submit(Outcome::Complete),
            Event::LoseReply,
            Event::Restart
        ])
    );
    let winner = run.trace.iter().find_map(|row| match row.event {
        Event::Submit(outcome) => Some(outcome),
        _ => None,
    });
    assert_eq!(run.live, winner);
    assert_eq!(run.journal, Vec::from_iter(winner));
    assert_eq!(run.replies, run.journal);
    let times = run
        .trace
        .iter()
        .map(|row| row.clock.elapsed())
        .collect::<Vec<_>>();
    assert_eq!(times, [10, 10, 10, 10, 11, 12, 12]);
}

#[test]
fn all_orders_repeat_exactly() -> Result<(), Error> {
    let mut seen = BTreeSet::new();
    for seed in 0..24 {
        let run = scenario(seed)?;
        check_replay(&run, &scenario(seed)?, &scenario(add(seed, 24)?)?);
        seen.insert(
            run.trace
                .iter()
                .take(4)
                .map(|row| row.event)
                .collect::<Vec<_>>(),
        );
    }
    check_count(seen.len());
    Ok(())
}

fn check_count(count: usize) {
    assert_eq!(count, 24);
}

#[test]
fn monotonic_retry_and_relative_restart() {
    for (elapsed, retry, wait) in [(9, 11, 19), (10, 11, 20), (11, 12, 21)] {
        let mut clock = Clock::new(Some(100));
        assert_eq!(clock.advance(elapsed), Ok(()));
        assert_eq!(clock.retry_due(110), Ok(retry));
        assert_eq!(clock.wait_due(10), Ok(wait));
    }
}

#[test]
fn wall_jumps_outage_and_checked_overflow() {
    let mut clock = Clock::new(None);
    assert_eq!(clock.advance(10), Ok(()));
    assert_eq!(clock.retry_due(100), Err(Error::Unavailable));
    clock.set_wall(Some(200));
    assert_eq!(clock.retry_due(100), Ok(11));
    clock.set_wall(Some(80));
    assert_eq!(clock.retry_due(100), Ok(31));
    assert_eq!(clock.advance(9), Err(Error::Past));
    assert_eq!(clock.wait_due(u64::MAX), Err(Error::Overflow));
    clock.set_wall(Some(u64::MAX));
    assert_eq!(clock.advance(11), Err(Error::Overflow));
    assert_eq!(clock.elapsed(), 10);
    assert_eq!(clock.wall(), Some(u64::MAX));
}

#[test]
fn replacement_and_equal_deadline_ties() {
    for (tie, expected) in [
        (Tie::StandaloneInsertion, [9, 5, 1]),
        (Tie::AdmittedRunId, [1, 5, 9]),
    ] {
        let mut timers = Timers::new(tie);
        for run in [9, 5, 1] {
            assert_eq!(timers.set(run, 10), Ok(1));
        }
        assert_eq!(timers.pop_due(9), None);
        for run in expected {
            assert_eq!(timers.pop_due(10), Some((run, 1)));
        }
        assert_eq!(timers.set(8, 12), Ok(1));
        assert_eq!(timers.set(8, 13), Ok(2));
        assert_eq!(timers.pop_due(12), None);
        assert_eq!(timers.pop_due(13), Some((8, 2)));
        assert_eq!(timers.pop_due(13), None);
        assert_eq!(timers.set(8, 13), Ok(3));
        assert!(timers.cancel(8));
        assert!(!timers.cancel(8));
        assert_eq!(timers.pop_due(13), None);
        assert_eq!(timers.set(8, 13), Ok(4));
        assert_eq!(timers.pop_due(13), Some((8, 4)));
    }
}

#[test]
fn cancellation_and_tick_share_a_deadline() {
    for (cancel_rank, expected) in [(0, None), (2, Some((42, 1)))] {
        let mut driver = Driver::new(Clock::new(None));
        let mut timers = Timers::new(Tie::AdmittedRunId);
        assert_eq!(timers.set(42, 10), Ok(1));
        assert_eq!(driver.schedule(10, cancel_rank, true), Ok(()));
        assert_eq!(driver.schedule(10, 1, false), Ok(()));
        let mut fired = Vec::new();
        assert_eq!(
            driver.run(2, |_, decision| {
                if decision.event {
                    timers.cancel(42);
                } else {
                    fired.push(timers.pop_due(decision.clock.elapsed()));
                }
                Ok(())
            }),
            Ok(())
        );
        assert_eq!(fired, [expected]);
    }
}

#[test]
fn tied_child_follows_cause_and_budget_is_enforced() {
    let mut driver = Driver::new(Clock::new(None));
    assert_eq!(driver.schedule(2, 3, "z"), Ok(()));
    assert_eq!(driver.schedule(2, 3, "a"), Ok(()));
    assert_eq!(driver.schedule(2, 1, "cause"), Ok(()));
    let mut seen = Vec::new();
    assert_eq!(
        driver.run(4, |driver, decision| {
            seen.push(decision.event);
            if decision.event == "cause" {
                driver.schedule(2, 0, "child")?;
            }
            Ok(())
        }),
        Ok(())
    );
    assert_eq!(seen, ["cause", "child", "z", "a"]);
    assert_eq!(driver.schedule(1, 0, "past"), Err(Error::Past));
    assert_eq!(driver.schedule(2, 0, "loop"), Ok(()));
    assert_eq!(
        driver.run(3, |driver, row| driver.schedule(2, 0, row.event)),
        Err(Error::Exhausted)
    );
    driver.serial = u64::MAX;
    assert_eq!(driver.schedule(2, 0, "overflow"), Err(Error::Overflow));
}
