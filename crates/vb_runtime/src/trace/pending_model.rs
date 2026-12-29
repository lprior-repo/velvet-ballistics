use super::{RunId, TraceEvent, TraceRing};
use crate::test_assertions::TestResult;
use std::collections::BTreeSet;
use vb_core::ids::StepIdx;

const ROWS: &str = include_str!("../../tests/fixtures/trace_pending.txt");

// Distinct step IDs keep two events for the same owner distinguishable.
fn event(owners: &str, position: u8) -> TestResult<TraceEvent> {
    let index = position.checked_sub(1).ok_or("positions start at one")?;
    let owner = owners
        .as_bytes()
        .get(usize::from(index))
        .ok_or("missing trace owner")?;
    let run = match owner {
        b'T' => RunId::new(7),
        b'P' => RunId::new(9),
        _ => return Err(format!("unknown owner in {owners}").into()),
    };
    Ok(TraceEvent::StepStarted {
        run,
        step: StepIdx::new(position.into()),
    })
}

fn events(owners: &str, positions: &str) -> TestResult<Vec<TraceEvent>> {
    positions
        .bytes()
        .map(|digit| event(owners, digit.checked_sub(b'0').ok_or("invalid position")?))
        .collect()
}

fn replay(owners: &str, limit: usize, selected: &str, pending: &str) -> TestResult {
    let mut ring = TraceRing::new(3);
    for position in 1..=u8::try_from(owners.len())? {
        check_condition!(ring.push(event(owners, position)?));
    }
    let history = ring.history.clone();
    let recorded = ring.recorded;
    let drained = ring.drain_for_run(RunId::new(7), limit);
    check_assert_eq!(drained, events(owners, selected)?, "{owners}/{limit}");
    check_assert_eq!(ring.pending_len(), pending.len());
    check_assert_eq!(ring.history, history);
    check_assert_eq!(ring.recorded, recorded);
    check_assert_eq!(ring.dropped(), 0);
    check_assert_eq!(ring.drain(), events(owners, pending)?, "{owners}/{limit}");
    check_condition!(ring.pending_is_empty());
    Ok(())
}

#[test]
fn replay_trace_pending() -> TestResult {
    let mut cases = BTreeSet::new();
    for row in ROWS.lines() {
        let [owners, limit, selected, pending]: [&str; 4] = row
            .split('|')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| format!("invalid row: {row}"))?;
        let limit = limit.parse()?;
        check_condition!(owners.len() <= 3 && matches!(limit, 0 | 1 | 2 | 4));
        check_condition!(cases.insert((owners, limit)));
        replay(owners, limit, selected, pending)?;
    }
    check_assert_eq!(cases.len(), (1 + 2 + 4 + 8) * 4);
    Ok(())
}
