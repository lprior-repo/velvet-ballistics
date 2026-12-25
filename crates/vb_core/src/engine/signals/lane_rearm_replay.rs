use super::{LaneRearm, lane_rearm};
use crate::frame::StepState;

fn ensure_equal<T>(actual: T, expected: T) -> Result<(), String>
where
    T: core::fmt::Debug + PartialEq,
{
    if actual == expected {
        Ok(())
    } else {
        Err(format!("expected {expected:?}, found {actual:?}"))
    }
}

fn parse_state(name: &str) -> Result<StepState, String> {
    match name {
        "Pending" => Ok(StepState::Pending),
        "Running" => Ok(StepState::Running),
        "Succeeded" => Ok(StepState::Succeeded),
        "Failed" => Ok(StepState::Failed),
        other => Err(format!("unexpected lane state {other}")),
    }
}

fn parse_decision(name: &str) -> Result<LaneRearm, String> {
    match name {
        "Pending" => Ok(LaneRearm::Pending),
        "Keep" => Ok(LaneRearm::Keep),
        "Refuse" => Ok(LaneRearm::Refuse),
        other => Err(format!("unexpected lane decision {other}")),
    }
}

#[test]
fn lane_rearm_replays_tlc_decisions() -> Result<(), String> {
    let fixture = include_str!("../../../tests/fixtures/lane_rearm.txt");
    let mut replayed = 0_usize;
    for row in fixture.lines() {
        let fields = row.split('|').collect::<Vec<_>>();
        let [state, handled, decision] = fields.as_slice() else {
            return Err(format!("malformed lane row: {row}"));
        };
        let handled = match *handled {
            "T" => true,
            "F" => false,
            other => return Err(format!("unexpected handled flag {other}")),
        };
        let state = parse_state(state)?;
        let expected = parse_decision(decision)?;
        ensure_equal(lane_rearm(state, handled), expected)?;
        replayed = replayed.checked_add(1).ok_or("row count overflow")?;
    }
    ensure_equal(replayed, 4)
}
