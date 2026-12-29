use super::{CoreError, RunFrame, StepIdx, StepState};
use crate::ids::RunId;

#[test]
fn lane_rearm_replays_tlc_writes() -> Result<(), Box<dyn std::error::Error>> {
    let mut targets = Vec::new();
    let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 1)?;
    frame.mark_succeeded(StepIdx::ZERO)?;
    let last = StepIdx::new(1);
    frame.write_step_state(last, StepState::Failed)?;
    for row in include_str!("../../tests/fixtures/rearm_writes.txt").lines() {
        let (index, expected) = row.split_once('|').ok_or("bad write row")?;
        let target = StepIdx::new(index.parse()?);
        targets.push(target.get());
        check_write(&mut frame, target, expected, row)?;
    }
    if targets != [2, 1] || frame.step_state(last)? != StepState::Pending {
        return Err("missing write".into());
    }
    Ok(())
}

fn check_write(
    frame: &mut RunFrame,
    target: StepIdx,
    expected: &str,
    row: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let last = StepIdx::new(1);
    let result = frame.rearm(target);
    match (expected, result, frame.step_state(last)?) {
        ("F", Err(CoreError::StepStateOutOfBounds { step }), StepState::Failed)
            if step == target =>
        {
            ()
        }
        ("P", Ok(()), StepState::Pending) => (),
        other => return Err(format!("{row}: unexpected {other:?}").into()),
    }
    if frame.step_state(StepIdx::ZERO)? != StepState::Succeeded {
        return Err("neighbor changed".into());
    }
    Ok(())
}
