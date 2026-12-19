use super::*;
fn dirty_frame() -> Result<RunFrame, CoreError> {
    let mut frame = RunFrame::new(RunId::new(7), StepIdx::ZERO, 3, 2)?;
    frame.mark_succeeded(StepIdx::ZERO)?;
    frame.mark_failed(StepIdx::new(1))?;
    frame.mark_cancelled(StepIdx::new(2))?;
    frame.set_pc(StepIdx::new(2))?;
    frame.charge_executed(7)?;
    frame.set_max_parallel_in_flight(9);
    frame.add_parallel_in_flight(2)?;
    frame.write_slot_with_taint(SlotIdx::ZERO, SlotValue::I64(41), Taint::Secret)?;
    frame.write_slot_with_taint(SlotIdx::new(1), SlotValue::Bool(false), Taint::Random)?;
    Ok(frame)
}

fn zero_slot_frame() -> Result<RunFrame, CoreError> {
    let mut frame = RunFrame::new(RunId::new(8), StepIdx::ZERO, 2, 0)?;
    frame.mark_running(StepIdx::ZERO)?;
    frame.charge_executed(4)?;
    frame.set_max_parallel_in_flight(9);
    frame.add_parallel_in_flight(2)?;
    Ok(frame)
}

type Failure = Box<dyn std::error::Error>;

fn outcome(result: CoreResult<()>) -> Result<String, Failure> {
    Ok(match result {
        Ok(()) => "Ok".into(),
        Err(CoreError::InvalidCompiledWorkflow {
            reason: "step_count_zero",
        }) => "ZeroSteps".into(),
        Err(CoreError::InvalidCompiledWorkflow {
            reason: "frame_dimension_mismatch",
        }) => "DimensionMismatch".into(),
        Err(CoreError::InvalidProgramCounter { step }) => format!("InvalidPC_{}", step.get()),
        Err(error) => return Err(error.into()),
    })
}

fn projection(frame: Option<&RunFrame>, identity: &str) -> Result<String, Failure> {
    let Some(f) = frame else {
        return Ok("FALSE|0|0|0|0|0|0|0|-|-|None".into());
    };
    let states = f
        .states
        .iter()
        .map(|s| format!("{s:?}"))
        .collect::<Vec<_>>()
        .join(",");
    let mut cells = Vec::new();
    for cell in &f.cells {
        cells.push(match cell {
            SlotCell::Empty => "empty",
            SlotCell::Value {
                value: SlotValue::I64(41),
                taint: Taint::Secret,
            } => "i64_41_Secret",
            SlotCell::Value {
                value: SlotValue::Bool(false),
                taint: Taint::Random,
            } => "bool_false_Random",
            other => return Err(format!("unmodeled cell: {other:?}").into()),
        });
    }
    if cells.is_empty() {
        cells.push("-");
    }
    Ok(format!(
        "TRUE|{}|{}|{}|{}|{}|{}|{}|{states}|{}|{identity}",
        f.run_id.get(),
        f.pc.get(),
        f.executed,
        f.step_count,
        f.slot_count,
        f.max_parallel_in_flight,
        f.parallel_in_flight,
        cells.join(",")
    ))
}

#[test]
fn frame_reuse_replays_tlc_edges() -> Result<(), Failure> {
    let mut rows = include_str!("../../tests/fixtures/frame_reuse.txt").lines();
    for case in [
        "CleanReuse",
        "DirtyReuse",
        "NewBadFirst",
        "NewPrecedence",
        "NewZeroSlots",
        "NewZeroSteps",
        "ReinitBadFirst",
        "ReinitPrecedence",
        "ReinitSlotMismatch",
        "ReinitStepMismatch",
        "ReinitZeroSlots",
        "ReinitZeroSteps",
    ] {
        let mut frame = match case {
            "CleanReuse" => None,
            "ReinitZeroSlots" => Some(zero_slot_frame()?),
            _ if case.starts_with("New") => None,
            _ => Some(dirty_frame()?),
        };
        let identity = if frame.is_some() { "Pooled" } else { "Fresh" };
        let turns = match case {
            "CleanReuse" => 2,
            "ReinitPrecedence" => 4,
            _ => 1,
        };
        for turn in 1..=turns {
            let row = rows.next().ok_or("missing frame reuse transition")?;
            let mut fields = row.splitn(9, '|');
            let [
                Some(name),
                Some(index),
                Some(op),
                Some(id),
                Some(pc),
                Some(steps),
                Some(slots),
                Some(verdict),
                Some(state),
            ] = std::array::from_fn(|_| fields.next())
            else {
                return Err(row.into());
            };
            check_assert_eq!((name, index.parse::<u16>()?), (case, turn));
            let args = (
                RunId::new(id.parse()?),
                StepIdx::new(pc.parse()?),
                steps.parse()?,
                slots.parse()?,
            );
            let result = match (op, frame.as_mut()) {
                ("new", None) => {
                    RunFrame::new(args.0, args.1, args.2, args.3).map(|f| frame = Some(f))
                }
                ("reinitialize", Some(f)) => {
                    let arrays = (f.states.as_ptr(), f.cells.as_ptr());
                    let result = f.reinitialize(args.0, args.1, args.2, args.3);
                    check_assert_eq!((f.states.as_ptr(), f.cells.as_ptr()), arrays);
                    result
                }
                _ => return Err(format!("invalid frame reuse operation {row}").into()),
            };
            check_assert_eq!(outcome(result)?, verdict);
            check_assert_eq!(projection(frame.as_ref(), identity)?, state);
        }
    }
    check_assert_eq!(rows.next(), None);
    Ok(())
}
