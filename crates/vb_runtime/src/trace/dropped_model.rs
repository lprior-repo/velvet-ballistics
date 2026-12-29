use super::{DroppedCommand, RunId, TraceEvent, TraceRing};
use std::collections::BTreeSet;

const ROWS: &str = include_str!("../../tests/fixtures/dropped_command.txt");

fn events(codes: &str) -> Vec<TraceEvent> {
    codes
        .chars()
        .map(|code| match code {
            'A' => TraceEvent::CommandDropped { run: RunId::new(7) },
            'B' => TraceEvent::CommandDropped { run: RunId::new(9) },
            'P' => TraceEvent::RunSubmitted { run: RunId::new(7) },
            _ => panic!("unexpected event {code}"),
        })
        .collect()
}

fn payload(code: &str) -> Option<DroppedCommand> {
    if code == "-" {
        return None;
    }
    let (kind, count) = code.split_at(1);
    let (run, ticket, reason) = match kind {
        "A" => (7, None, "unavailable"),
        "B" => (9, Some(43), "expired"),
        _ => panic!("unexpected payload {code}"),
    };
    Some(DroppedCommand {
        run: RunId::new(run),
        ticket,
        reason: reason.into(),
        total: count.parse().unwrap(),
    })
}

fn replay(path: &str, takes: &str) -> TraceRing {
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
            'T' => assert_eq!(
                ring.take_dropped_command(),
                payload(expected.next().unwrap()),
                "{path}"
            ),
            _ => panic!("unexpected action {action}"),
        }
    }
    assert_eq!(expected.next(), None);
    ring
}

#[test]
fn replay_dropped_command() {
    let mut paths = BTreeSet::new();
    for row in ROWS.lines() {
        let [path, takes, latest, count, lost, pending, history]: [&str; 7] =
            row.split('|').collect::<Vec<_>>().try_into().unwrap();
        assert!(path.len() == 4 && paths.insert(path));
        let mut ring = replay(path, takes);
        assert_eq!(ring.commands_dropped.to_string(), count, "{path}");
        assert_eq!(ring.dropped().to_string(), lost, "{path}");
        assert_eq!(ring.drain(), events(pending), "{path}");
        let actual: Vec<_> = ring
            .history
            .iter()
            .map(|(_, event)| event.clone())
            .collect();
        assert_eq!(actual, events(history), "{path}");
        assert_eq!(ring.take_dropped_command(), payload(latest), "{path}");
        assert_eq!(ring.take_dropped_command(), None, "{path}");
    }
    assert_eq!(paths.len(), 4usize.pow(4));
}
