//! `specs/tla/CompletionWatermark.tla`, edge by edge.

use super::{CompletionDrain, CompletionWatermark, CompletionWatermarkError as Refusal};
use crate::runtime::tlc_paths::Check;
use vb_core::RunId;

const RUN: RunId = RunId::new(1);

fn digits(text: &str) -> Vec<u64> {
    text.bytes().map(|digit| u64::from(digit - b'0')).collect()
}

/// `boundary:pending:waiters`
fn load(shape: &str) -> Check<CompletionWatermark> {
    let [boundary, pending, waiters] = shape.split(':').collect::<Vec<_>>()[..] else {
        return Err(shape.into());
    };
    let mut watermark = CompletionWatermark::from_boundary(RUN, boundary.parse()?, 2, 1);
    watermark.pending = digits(pending);
    watermark.waiters = digits(waiters);
    Ok(watermark)
}

fn show(watermark: &CompletionWatermark) -> String {
    let text = |numbers: &[u64]| {
        let mut numbers = numbers.to_vec();
        numbers.sort_unstable();
        numbers.iter().map(u64::to_string).collect::<String>()
    };
    format!(
        "{}:{}:{}",
        watermark.boundary(),
        text(&watermark.pending),
        text(&watermark.waiters)
    )
}

fn refusal(error: Refusal) -> String {
    String::from(match error {
        Refusal::WrongRun { .. } => "WrongRun",
        Refusal::InvalidSequence { .. } => "Invalid",
        Refusal::Duplicate { .. } => "Duplicate",
        Refusal::QueueFull { .. } => "Full",
    })
}

fn serve(watermark: &mut CompletionWatermark, op: &str) -> Check<String> {
    let split = op.len().checked_sub(1).ok_or("empty operation")?;
    let (op, number) = op.split_at_checked(split).ok_or("invalid operation")?;
    let number = number.parse()?;
    let run = if op == "other" { RunId::new(2) } else { RUN };
    if op == "wait" {
        return Ok(watermark
            .register_waiter(number)
            .map_or_else(refusal, |()| String::from("Ok:")));
    }
    Ok(match watermark.complete(run, number) {
        Ok(CompletionDrain { boundary, drained }) => {
            check_assert_eq!(boundary, watermark.boundary());
            let drained: String = drained.iter().map(u64::to_string).collect();
            format!("Ok:{drained}")
        }
        Err(error) => refusal(error),
    })
}

#[test]
fn completion_watermark_replays_every_tlc_edge() -> Check {
    let mut rows = 0;
    for row in include_str!("../../../tests/fixtures/completion_watermark.txt").lines() {
        let [from, op, ..] = row.split('|').collect::<Vec<_>>()[..] else {
            return Err(row.into());
        };
        let mut watermark = load(from)?;
        let reply = serve(&mut watermark, op)?;
        check_assert_eq!(format!("{from}|{op}|{reply}|{}", show(&watermark)), row);
        rows += 1;
    }
    check_assert_eq!(rows, 312);
    Ok(())
}

/// Reach every source through production calls, including both insertion orders
/// for a full pending queue. Retry reconstructs only the committed prefix.
#[test]
fn completion_watermark_replays_retries_from_live_frontiers() -> Check {
    let mut todo = vec![CompletionWatermark::new(RUN, 2, 1)];
    let mut seen = Vec::new();
    while let Some(state) = todo.pop() {
        if seen.contains(&state) {
            continue;
        }
        let from = show(&state);
        let edges = include_str!("../../../tests/fixtures/completion_watermark.txt")
            .lines()
            .chain(include_str!("../../../tests/fixtures/completion_retry.txt").lines())
            .filter(|row| row.split('|').next() == Some(from.as_str()));
        let successors = edges
            .map(|row| replay_live(&state, row))
            .collect::<Check<Vec<_>>>()?;
        check_assert_eq!(successors.len(), 9, "{from}");
        todo.extend(successors);
        seen.push(state);
    }
    check_assert_eq!(seen.len(), 51);
    Ok(())
}

fn replay_live(state: &CompletionWatermark, row: &str) -> Check<CompletionWatermark> {
    let [_, op, reply, after] = row.split('|').collect::<Vec<_>>()[..] else {
        return Err(row.into());
    };
    let mut next = state.clone();
    if op == "retry" {
        next = CompletionWatermark::from_boundary(RUN, state.boundary(), 2, 1);
        check_assert_eq!(reply, "Ok:");
        check_assert_eq!((next.pending_len(), next.waiter_len()), (0, 0));
    } else {
        check_assert_eq!(serve(&mut next, op)?, reply, "{row}");
    }
    check_assert_eq!(show(&next), after, "{row}");
    Ok(next)
}

#[test]
fn full_four_receipt_gap_releases_both_interior_waiters() -> Check {
    let mut tracker = CompletionWatermark::new(RUN, 4, 2);
    tracker.register_waiter(2)?;
    tracker.register_waiter(4)?;
    for seq in 2..=5 {
        check_condition!(tracker.complete(RUN, seq)?.drained.is_empty());
    }
    check_assert_eq!(show(&tracker), "0:2345:24");
    check_assert_eq!(&*tracker.complete(RUN, 1)?.drained, &[1, 2, 3, 4, 5]);
    check_assert_eq!(show(&tracker), "5::");
    Ok(())
}

#[test]
fn sparse_full_queue_preserves_waiters_and_refusal_priority() -> Check {
    let mut tracker = CompletionWatermark::new(RUN, 3, 2);
    for seq in [4, 6, 8] {
        tracker.complete(RUN, seq)?;
    }
    tracker.register_waiter(4)?;
    tracker.register_waiter(8)?;
    let before = tracker.clone();
    let other = RunId::new(2);
    for (run, seq, error) in [
        (RUN, 2, Refusal::QueueFull { capacity: 3 }),
        (
            other,
            7,
            Refusal::WrongRun {
                expected: RUN,
                actual: other,
            },
        ),
        (RUN, 0, Refusal::InvalidSequence { seq: 0 }),
        (RUN, 4, Refusal::Duplicate { seq: 4 }),
    ] {
        check_assert_eq!(tracker.complete(run, seq), Err(error));
        check_assert_eq!(tracker, before);
    }
    Ok(())
}

#[test]
fn wrong_run_cannot_extend_a_later_gap_drain() -> Check {
    let mut tracker = CompletionWatermark::new(RUN, 3, 2);
    tracker.register_waiter(2)?;
    tracker.register_waiter(3)?;
    tracker.complete(RUN, 4)?;
    let other = RunId::new(2);
    check_assert_eq!(
        tracker.complete(other, 5),
        Err(Refusal::WrongRun {
            expected: RUN,
            actual: other
        })
    );
    check_assert_eq!(&*tracker.complete(RUN, 1)?.drained, &[1]);
    check_assert_eq!(&*tracker.complete(RUN, 2)?.drained, &[2]);
    check_assert_eq!(show(&tracker), "2:4:3");
    check_assert_eq!(&*tracker.complete(RUN, 3)?.drained, &[3, 4]);
    check_assert_eq!(show(&tracker), "4::");
    Ok(())
}
