use super::RunFrame;
use crate::errors::CoreError;
use crate::ids::{RunId, SlotIdx, StepIdx, SymbolId};
use crate::value::{SlotCell, SlotValue, Taint};
use std::error::Error;

const FIXTURE: &str = include_str!("../../tests/fixtures/frame_slots.txt");
const CASE_TURNS: [(&str, u16); 2] = [("Refusals", 14), ("Writes", 22)];

fn parse_value(text: &str) -> Result<SlotValue, Box<dyn Error>> {
    match text {
        "Null" => Ok(SlotValue::Null),
        "Bool:false" => Ok(SlotValue::Bool(false)),
        "Bool:true" => Ok(SlotValue::Bool(true)),
        "I64:7" => Ok(SlotValue::I64(7)),
        "I64:9" => Ok(SlotValue::I64(9)),
        "Symbol:2" => Ok(SlotValue::Symbol(SymbolId::new(2))),
        _ => Err(format!("unknown slot value {text}").into()),
    }
}

fn value_text(value: SlotValue) -> String {
    match value {
        SlotValue::Null => "Null".to_owned(),
        SlotValue::Bool(value) => format!("Bool:{value}"),
        SlotValue::I64(value) => format!("I64:{value}"),
        SlotValue::Symbol(id) => format!("Symbol:{}", id.get()),
        other => format!("Unsupported:{other}"),
    }
}

fn parse_taint(text: &str) -> Result<Taint, Box<dyn Error>> {
    match text {
        "Clean" => Ok(Taint::Clean),
        "DerivedFromSecret" => Ok(Taint::DerivedFromSecret),
        "Secret" => Ok(Taint::Secret),
        "Random" => Ok(Taint::Random),
        "TimeDependent" => Ok(Taint::TimeDependent),
        _ => Err(format!("unknown taint {text}").into()),
    }
}

fn taint_text(taint: Taint) -> &'static str {
    match taint {
        Taint::Clean => "Clean",
        Taint::DerivedFromSecret => "DerivedFromSecret",
        Taint::Secret => "Secret",
        Taint::Random => "Random",
        Taint::TimeDependent => "TimeDependent",
    }
}

fn error_text(error: &CoreError) -> String {
    match error {
        CoreError::SlotOutOfBounds { slot } => format!("OutOfBounds:{}", slot.get()),
        CoreError::SlotUninitialized { slot } => format!("Uninitialized:{}", slot.get()),
        other => format!("UnexpectedError:{other}"),
    }
}

fn actual_disposition(
    frame: &mut RunFrame,
    op: &str,
    slot: SlotIdx,
    value: SlotValue,
    taint: Taint,
) -> String {
    match op {
        "write_slot" => match frame.write_slot(slot, value) {
            Ok(()) => "Ok".to_owned(),
            Err(error) => error_text(&error),
        },
        "write_slot_with_taint" => match frame.write_slot_with_taint(slot, value, taint) {
            Ok(()) => "Ok".to_owned(),
            Err(error) => error_text(&error),
        },
        "write_taint" => match frame.write_taint(slot, taint) {
            Ok(()) => "Ok".to_owned(),
            Err(error) => error_text(&error),
        },
        "read_slot" => match frame.read_slot(slot) {
            Ok(value) => format!("OkValue:{}", value_text(*value)),
            Err(error) => error_text(&error),
        },
        "read_taint" => match frame.read_taint(slot) {
            Ok(taint) => format!("OkTaint:{}", taint_text(taint)),
            Err(error) => error_text(&error),
        },
        _ => format!("UnknownOperation:{op}"),
    }
}

fn expected_frame(
    before: &RunFrame,
    expected_slots: &str,
    expected_taints: &str,
) -> Result<RunFrame, Box<dyn Error>> {
    let mut expected = before.clone();
    let mut values = expected_slots.split(',');
    let mut markers = expected_taints.split(',');
    for cell in &mut expected.cells {
        let marker = parse_taint(markers.next().ok_or("missing taint")?)?;
        *cell = match values.next().ok_or("missing cell")? {
            "Empty" if marker == Taint::Clean => SlotCell::Empty,
            raw => SlotCell::Value {
                value: parse_value(raw)?,
                taint: marker,
            },
        };
    }
    check_assert_eq!((values.next(), markers.next()), (None, None));
    Ok(expected)
}

#[test]
fn frame_slots_replay_tlc_edges() -> Result<(), Box<dyn Error>> {
    let mut rows = FIXTURE.lines();
    for (case, turns) in CASE_TURNS {
        let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, 2)?;
        for turn in 1..=turns {
            let row = rows.next().ok_or("missing frame slot replay row")?;
            let mut fields = row.split('|');
            let [
                Some(row_case),
                Some(row_turn),
                Some(op),
                Some(raw_slot),
                Some(raw_value),
                Some(raw_taint),
                Some(expected_result),
                Some(expected_slots),
                Some(expected_taints),
                Some(expected_count),
                Some(expected_run),
                Some(expected_pc),
                Some(expected_executed),
                Some(expected_steps),
                Some(expected_slot_count),
                Some(expected_limit),
                Some(expected_in_flight),
                Some(expected_state),
                Some(expected_same),
                None,
            ] = std::array::from_fn(|_| fields.next())
            else {
                return Err(format!("malformed frame slot row {row}").into());
            };
            let actual_turn = row_turn.parse::<u16>()?;
            if row_case != case || actual_turn != turn {
                return Err(format!("unexpected frame slot case/turn {row}").into());
            }
            let slot = SlotIdx::new(raw_slot.parse::<u16>()?);
            let value = if raw_value == "-" {
                SlotValue::Null
            } else {
                parse_value(raw_value)?
            };
            let taint = if raw_taint == "-" {
                Taint::Clean
            } else {
                parse_taint(raw_taint)?
            };
            let before = frame.clone();
            let disposition = actual_disposition(&mut frame, op, slot, value, taint);
            if disposition != expected_result {
                return Err(format!("disposition mismatch: {row}; observed {disposition}").into());
            }

            let same = expected_same.parse::<bool>()?;
            check_assert_eq!(frame == before, same);
            let expected = expected_frame(&before, expected_slots, expected_taints)?;
            // Step changes only cells. Replay must see the complete post-state,
            // never the stale pre-write image, even for a taint-only update.
            let (cursor, cells) = super::replay_view(&mut frame);
            check_assert_eq!(cells, expected.cells.as_ref(), "{row}");
            check_assert_eq!(cells == before.cells.as_ref(), same, "{row}");
            check_assert_eq!(*cursor.pc, StepIdx::new(expected_pc.parse()?));
            check_assert_eq!(*cursor.executed, expected_executed.parse::<u64>()?);
            check_assert_eq!(cursor.step_count, expected_steps.parse::<u16>()?);
            check_assert_eq!(&frame, &expected);
            check_assert_eq!(frame.written_slot_count(), expected_count.parse::<u64>()?);
            check_assert_eq!(frame.run_id(), RunId::new(expected_run.parse()?));
            check_assert_eq!(frame.pc(), StepIdx::new(expected_pc.parse()?));
            check_assert_eq!(frame.executed(), expected_executed.parse::<u64>()?);
            check_assert_eq!(frame.step_count(), expected_steps.parse::<u16>()?);
            check_assert_eq!(frame.slot_count(), expected_slot_count.parse::<u16>()?);
            check_assert_eq!(
                frame.max_parallel_in_flight(),
                expected_limit.parse::<u16>()?
            );
            check_assert_eq!(
                frame.parallel_in_flight(),
                expected_in_flight.parse::<u16>()?
            );
            check_assert_eq!(
                format!("{:?}", frame.step_state(StepIdx::ZERO)?),
                expected_state
            );
        }
    }
    check_assert_eq!(rows.next(), None);
    Ok(())
}
