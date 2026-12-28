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
    let (op, number) = op.split_at(op.len() - 1);
    let number = number.parse()?;
    let run = if op == "other" { RunId::new(2) } else { RUN };
    if op == "wait" {
        return Ok(watermark
            .register_waiter(number)
            .map_or_else(refusal, |()| String::from("Ok:")));
    }
    Ok(match watermark.complete(run, number) {
        Ok(CompletionDrain { boundary, drained }) => {
            assert_eq!(boundary, watermark.boundary());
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
        assert_eq!(format!("{from}|{op}|{reply}|{}", show(&watermark)), row);
        rows += 1;
    }
    assert_eq!(rows, 312);
    Ok(())
}
