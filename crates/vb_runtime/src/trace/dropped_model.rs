use super::{DroppedCommand, RunId, TraceEvent, TraceRing};
use crate::test_assertions::TestResult;
use std::collections::BTreeSet;

const ROWS: &str = include_str!("../../tests/fixtures/dropped_command.txt");

fn events(codes: &str) -> TestResult<Vec<TraceEvent>> {
    codes
        .chars()
        .map(|code| {
            Ok(match code {
                'A' => TraceEvent::CommandDropped { run: RunId::new(7) },
                'B' => TraceEvent::CommandDropped { run: RunId::new(9) },
                'P' => TraceEvent::RunSubmitted { run: RunId::new(7) },
                _ => return Err(format!("unexpected event {code}").into()),
            })
        })
        .collect()
}

fn payload(code: &str) -> TestResult<Option<DroppedCommand>> {
    if code == "-" {
        return Ok(None);
    }
    let (kind, count) = code.split_at_checked(1).ok_or("invalid dropped payload")?;
    let (run, ticket, reason) = match kind {
        "A" => (7, None, "unavailable"),
        "B" => (9, Some(43), "expired"),
        _ => return Err(format!("unexpected payload {code}").into()),
    };
    Ok(Some(DroppedCommand {
        run: RunId::new(run),
        ticket,
        reason: reason.into(),
        total: count.parse()?,
    }))
}

fn replay(path: &str, takes: &str) -> TestResult<TraceRing> {
    let mut ring = TraceRing::new(2);
    let mut expected = takes.split_terminator(',');
    for action in path.chars() {
        match action {
            'A' => ring.record_dropped_command(RunId::new(7), "unavailable".into()),
            'B' => {
                ring.record_dropped_command_with_ticket(RunId::new(9), Some(43), "expired".into())
            }
            'P' => {
                let _ = ring.push(TraceEvent::RunSubmitted { run: RunId::new(7) });
            }
            'T' => check_assert_eq!(
                ring.take_dropped_command(),
                payload(expected.next().ok_or("missing take result")?)?,
                "{path}"
            ),
            _ => return Err(format!("unexpected action {action}").into()),
        }
    }
    check_assert_eq!(expected.next(), None);
    Ok(ring)
}

#[test]
fn replay_dropped_command() -> TestResult {
    let mut paths = BTreeSet::new();
    for row in ROWS.lines() {
        let [path, takes, latest, count, lost, pending, history]: [&str; 7] = row
            .split('|')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| format!("invalid row: {row}"))?;
        check_condition!(path.len() == 4 && paths.insert(path));
        let mut ring = replay(path, takes)?;
        check_assert_eq!(ring.commands_dropped.to_string(), count, "{path}");
        check_assert_eq!(ring.dropped().to_string(), lost, "{path}");
        check_assert_eq!(ring.drain(), events(pending)?, "{path}");
        let actual: Vec<_> = ring
            .history
            .iter()
            .map(|(_, event)| event.clone())
            .collect();
        check_assert_eq!(actual, events(history)?, "{path}");
        check_assert_eq!(ring.take_dropped_command(), payload(latest)?, "{path}");
        check_assert_eq!(ring.take_dropped_command(), None, "{path}");
    }
    check_assert_eq!(paths.len(), 4usize.pow(4));
    Ok(())
}
