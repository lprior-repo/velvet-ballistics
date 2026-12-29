#![forbid(unsafe_code)]

use super::for_each::for_each_next;
use super::helpers::{build_iterator_state, decode_iterator_state, expect_list};
use super::reduce::reduce_next;
use vb_core::frame::{RunFrame, StepState};
use vb_core::ids::{RunId, SlotIdx, StepIdx};
use vb_core::value::SlotValue;
use vb_core::value_store::ValueStore;
use vb_core::{EngineError, EngineSignal};

const STATE: SlotIdx = SlotIdx::new(0);
const ITEM: SlotIdx = SlotIdx::new(1);
const ACC: SlotIdx = SlotIdx::new(2);
const BODY: StepIdx = StepIdx::new(1);
const DONE: StepIdx = StepIdx::new(2);

fn complete_body(run: &mut RunFrame) -> Result<(), EngineError> {
    run.mark_running(BODY)?;
    run.mark_succeeded(BODY)?;
    run.set_pc(StepIdx::ZERO)
}

// Kani also compiles this harness without cfg(test). Keep its direct assertions
// and concrete engine error type, without allocating diagnostic strings.
#[cfg(all(kani, not(test)))]
use core::{assert as check_condition, assert_eq as check_assert_eq};
#[cfg(all(kani, not(test)))]
type ExerciseResult = Result<(), EngineError>;
#[cfg(test)]
use crate::test_assertions::TestResult as ExerciseResult;

fn exercise(
    next: impl Fn(&mut RunFrame, &mut ValueStore) -> Result<EngineSignal, EngineError>,
) -> ExerciseResult {
    let mut run = RunFrame::new(RunId::new(1), BODY, 3, 3)?;
    let mut store = ValueStore::new();
    let source = store.insert_list([SlotValue::I64(7), SlotValue::I64(8)])?;
    let state = store.insert_list(build_iterator_state(source, 1)?)?;
    run.write_slot(STATE, SlotValue::List(state))?;
    run.write_slot(ITEM, SlotValue::I64(7))?;
    run.write_slot(ACC, SlotValue::I64(42))?;
    complete_body(&mut run)?;
    check_condition!(matches!(
        next(&mut run, &mut store)?,
        EngineSignal::Continue
    ));
    check_assert_eq!(run.pc(), BODY);
    check_assert_eq!(run.executed(), 1);
    check_assert_eq!(run.step_state(BODY)?, StepState::Pending);
    check_assert_eq!(*run.read_slot(ITEM)?, SlotValue::I64(8));
    let advanced = expect_list(*run.read_slot(STATE)?)?;
    check_assert_eq!(decode_iterator_state(store.list(advanced)?)?, (source, 2));
    check_assert_eq!(*run.read_slot(ACC)?, SlotValue::I64(42));
    complete_body(&mut run)?;
    check_condition!(matches!(
        next(&mut run, &mut store)?,
        EngineSignal::Continue
    ));
    check_assert_eq!(run.pc(), DONE);
    check_assert_eq!(run.executed(), 2);
    check_assert_eq!(run.step_state(BODY)?, StepState::Succeeded);
    check_assert_eq!(*run.read_slot(ACC)?, SlotValue::I64(42));
    Ok(())
}

// Three slots, steps and stored lists, plus the traversal exit.
#[cfg_attr(test, test)]
#[cfg_attr(kani, kani::proof)]
#[cfg_attr(kani, kani::unwind(4))]
fn for_each_succeeded_reentry() {
    let result = exercise(|run, store| for_each_next(run, store, STATE, BODY, DONE, Some(ITEM)));
    assert!(result.is_ok());
    #[cfg(kani)]
    kani::cover!(result.is_ok(), "for_each reentered then exhausted");
}

#[cfg_attr(test, test)]
#[cfg_attr(kani, kani::proof)]
#[cfg_attr(kani, kani::unwind(4))]
fn reduce_succeeded_reentry() {
    let result = exercise(|run, store| reduce_next(run, store, STATE, ACC, BODY, DONE, Some(ITEM)));
    assert!(result.is_ok());
    #[cfg(kani)]
    kani::cover!(result.is_ok(), "reduce reentered then exhausted");
}
