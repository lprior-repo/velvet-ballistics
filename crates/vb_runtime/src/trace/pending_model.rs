use super::{RunId, TraceEvent, TraceRing};
use std::collections::BTreeSet;
use vb_core::ids::StepIdx;

const ROWS: &str = include_str!("../../tests/fixtures/trace_pending.txt");

// Distinct step IDs keep two events for the same owner distinguishable.
fn event(owners: &str, position: u8) -> TraceEvent {
    let owner = owners.as_bytes()[usize::from(position - 1)];
    let run = match owner {
        b'T' => RunId::new(7),
        b'P' => RunId::new(9),
        _ => panic!("unknown owner in {owners}"),
    };
    TraceEvent::StepStarted {
        run,
        step: StepIdx::new(position.into()),
    }
}

fn events(owners: &str, positions: &str) -> Vec<TraceEvent> {
    positions
        .bytes()
        .map(|digit| event(owners, digit - b'0'))
        .collect()
}

fn replay(owners: &str, limit: usize, selected: &str, pending: &str) {
    let mut ring = TraceRing::new(3);
    for position in 1..=u8::try_from(owners.len()).unwrap() {
        assert!(ring.push(event(owners, position)));
    }
    let history = ring.history.clone();
    let recorded = ring.recorded;
    let drained = ring.drain_for_run(RunId::new(7), limit);
    assert_eq!(drained, events(owners, selected), "{owners}/{limit}");
    assert_eq!(ring.pending_len(), pending.len());
    assert_eq!(ring.history, history);
    assert_eq!(ring.recorded, recorded);
    assert_eq!(ring.dropped(), 0);
    assert_eq!(ring.drain(), events(owners, pending), "{owners}/{limit}");
    assert!(ring.pending_is_empty());
}

#[test]
fn replay_trace_pending() {
    let mut cases = BTreeSet::new();
    for row in ROWS.lines() {
        let [owners, limit, selected, pending]: [&str; 4] =
            row.split('|').collect::<Vec<_>>().try_into().unwrap();
        let limit = limit.parse().unwrap();
        assert!(owners.len() <= 3 && matches!(limit, 0 | 1 | 2 | 4));
        assert!(cases.insert((owners, limit)));
        replay(owners, limit, selected, pending);
    }
    assert_eq!(cases.len(), (1 + 2 + 4 + 8) * 4);
}
