#![forbid(unsafe_code)]

use crate::errors::CoreError;
use crate::frame::{RunFrame, StepState, is_valid_step_state_transition};
use crate::ids::{ListId, ObjectId, RunId, SlotIdx, StepIdx, SymbolId};
use crate::value::{SlotValue, Taint};

use proptest::prelude::*;

fn make_frame() -> crate::errors::CoreResult<RunFrame> {
    RunFrame::new(RunId::new(1), StepIdx::ZERO, 4, 4)
}

fn make_frame_with(slots: u16) -> crate::errors::CoreResult<RunFrame> {
    RunFrame::new(RunId::new(1), StepIdx::ZERO, 4, slots)
}

#[test]
fn frame_creation_valid_config_returns_ok() {
    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 2);
    assert!(frame.is_ok());
}

#[test]
fn frame_creation_valid_config_has_correct_dimensions() -> Result<(), Box<dyn std::error::Error>> {
    let frame = RunFrame::new(RunId::new(42), StepIdx::new(1), 5, 3);
    let frame = frame.map_err(|e| format!("frame creation failed: {e:?}"))?;
    check_assert_eq!(frame.run_id(), RunId::new(42));
    check_assert_eq!(frame.pc(), StepIdx::new(1));
    check_assert_eq!(frame.step_count(), 5);
    check_assert_eq!(frame.slot_count(), 3);
    Ok(())
}

#[test]
fn frame_creation_zero_step_count_returns_invalid_compiled_workflow() {
    let result = RunFrame::new(RunId::new(1), StepIdx::ZERO, 0, 2);
    assert_eq!(
        result,
        Err(CoreError::InvalidCompiledWorkflow {
            reason: "step_count_zero"
        })
    );
}

#[test]
fn frame_creation_first_step_oob_returns_invalid_program_counter() {
    let result = RunFrame::new(RunId::new(1), StepIdx::new(5), 3, 2);
    assert_eq!(
        result,
        Err(CoreError::InvalidProgramCounter {
            step: StepIdx::new(5)
        })
    );
}

#[test]
fn frame_creation_first_step_at_exact_step_count_returns_invalid_program_counter() {
    let result = RunFrame::new(RunId::new(1), StepIdx::new(4), 4, 2);
    assert_eq!(
        result,
        Err(CoreError::InvalidProgramCounter {
            step: StepIdx::new(4)
        })
    );
}

#[test]
fn frame_creation_slot_count_zero_is_valid() -> Result<(), Box<dyn std::error::Error>> {
    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 0);
    check_condition!(frame.is_ok());
    let frame = frame.map_err(|e| format!("expected ok: {e:?}"))?;
    check_assert_eq!(frame.slot_count(), 0);
    Ok(())
}

#[test]
fn slot_write_read_i64_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    frame
        .write_slot(SlotIdx::ZERO, SlotValue::I64(42))
        .map_err(|e| format!("write: {e:?}"))?;
    let value = frame
        .read_slot(SlotIdx::ZERO)
        .map_err(|e| format!("read: {e:?}"))?;
    check_assert_eq!(value, &SlotValue::I64(42));
    Ok(())
}

#[test]
fn slot_write_read_i64_negative() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    frame
        .write_slot(SlotIdx::new(1), SlotValue::I64(-999))
        .map_err(|e| format!("write: {e:?}"))?;
    let value = frame
        .read_slot(SlotIdx::new(1))
        .map_err(|e| format!("read: {e:?}"))?;
    check_assert_eq!(value, &SlotValue::I64(-999));
    Ok(())
}

#[test]
fn slot_write_read_bool_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    frame
        .write_slot(SlotIdx::new(2), SlotValue::Bool(true))
        .map_err(|e| format!("write: {e:?}"))?;
    let value = frame
        .read_slot(SlotIdx::new(2))
        .map_err(|e| format!("read: {e:?}"))?;
    check_assert_eq!(value, &SlotValue::Bool(true));
    Ok(())
}

#[test]
fn slot_write_read_bool_false() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    frame
        .write_slot(SlotIdx::ZERO, SlotValue::Bool(false))
        .map_err(|e| format!("write: {e:?}"))?;
    let value = frame
        .read_slot(SlotIdx::ZERO)
        .map_err(|e| format!("read: {e:?}"))?;
    check_assert_eq!(value, &SlotValue::Bool(false));
    Ok(())
}

#[test]
fn slot_write_read_null_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    frame
        .write_slot(SlotIdx::new(3), SlotValue::Null)
        .map_err(|e| format!("write: {e:?}"))?;
    let value = frame
        .read_slot(SlotIdx::new(3))
        .map_err(|e| format!("read: {e:?}"))?;
    check_assert_eq!(value, &SlotValue::Null);
    Ok(())
}

#[test]
fn slot_write_read_symbol_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    let sym = SymbolId::new(7);
    frame
        .write_slot(SlotIdx::ZERO, SlotValue::Symbol(sym))
        .map_err(|e| format!("write: {e:?}"))?;
    let value = frame
        .read_slot(SlotIdx::ZERO)
        .map_err(|e| format!("read: {e:?}"))?;
    check_assert_eq!(value, &SlotValue::Symbol(SymbolId::new(7)));
    Ok(())
}

#[test]
fn slot_write_read_list_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    let list = ListId::new(99);
    frame
        .write_slot(SlotIdx::new(2), SlotValue::List(list))
        .map_err(|e| format!("write: {e:?}"))?;
    let value = frame
        .read_slot(SlotIdx::new(2))
        .map_err(|e| format!("read: {e:?}"))?;
    check_assert_eq!(value, &SlotValue::List(ListId::new(99)));
    Ok(())
}

#[test]
fn slot_write_read_object_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    let obj = ObjectId::new(33);
    frame
        .write_slot(SlotIdx::new(1), SlotValue::Object(obj))
        .map_err(|e| format!("write: {e:?}"))?;
    let value = frame
        .read_slot(SlotIdx::new(1))
        .map_err(|e| format!("read: {e:?}"))?;
    check_assert_eq!(value, &SlotValue::Object(ObjectId::new(33)));
    Ok(())
}

#[test]
fn slot_overwrite_last_write_wins_i64() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    frame
        .write_slot(SlotIdx::ZERO, SlotValue::I64(10))
        .map_err(|e| format!("write1: {e:?}"))?;
    frame
        .write_slot(SlotIdx::ZERO, SlotValue::I64(20))
        .map_err(|e| format!("write2: {e:?}"))?;
    check_assert_eq!(frame.read_slot(SlotIdx::ZERO), Ok(&SlotValue::I64(20)));
    Ok(())
}

#[test]
fn slot_overwrite_last_write_wins_type_change() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    frame
        .write_slot(SlotIdx::ZERO, SlotValue::I64(1))
        .map_err(|e| format!("write1: {e:?}"))?;
    frame
        .write_slot(SlotIdx::ZERO, SlotValue::Bool(true))
        .map_err(|e| format!("write2: {e:?}"))?;
    check_assert_eq!(frame.read_slot(SlotIdx::ZERO), Ok(&SlotValue::Bool(true)));
    Ok(())
}

#[test]
fn write_slot_oob_returns_slot_out_of_bounds() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    let result = frame.write_slot(SlotIdx::new(99), SlotValue::I64(1));
    check_assert_eq!(
        result,
        Err(CoreError::SlotOutOfBounds {
            slot: SlotIdx::new(99)
        })
    );
    Ok(())
}

#[test]
fn read_slot_oob_returns_slot_out_of_bounds() -> Result<(), Box<dyn std::error::Error>> {
    let frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    let result = frame.read_slot(SlotIdx::new(999));
    check_assert_eq!(
        result,
        Err(CoreError::SlotOutOfBounds {
            slot: SlotIdx::new(999)
        })
    );
    Ok(())
}

#[test]
fn step_state_oob_returns_step_state_out_of_bounds() -> Result<(), Box<dyn std::error::Error>> {
    let frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    let result = frame.step_state(StepIdx::new(99));
    check_assert_eq!(
        result,
        Err(CoreError::StepStateOutOfBounds {
            step: StepIdx::new(99)
        })
    );
    Ok(())
}

#[test]
fn mark_running_oob_returns_step_state_out_of_bounds() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    let result = frame.mark_running(StepIdx::new(50));
    check_assert_eq!(
        result,
        Err(CoreError::StepStateOutOfBounds {
            step: StepIdx::new(50)
        })
    );
    Ok(())
}

#[test]
fn read_uninitialized_slot_returns_slot_uninitialized() -> Result<(), Box<dyn std::error::Error>> {
    let frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    let result = frame.read_slot(SlotIdx::ZERO);
    check_assert_eq!(
        result,
        Err(CoreError::SlotUninitialized {
            slot: SlotIdx::ZERO
        })
    );
    Ok(())
}

#[test]
fn read_taint_uninitialized_slot_returns_slot_uninitialized()
-> Result<(), Box<dyn std::error::Error>> {
    let frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    let result = frame.read_taint(SlotIdx::ZERO);
    check_assert_eq!(
        result,
        Err(CoreError::SlotUninitialized {
            slot: SlotIdx::ZERO
        })
    );
    Ok(())
}

#[test]
fn write_taint_uninitialized_slot_returns_slot_uninitialized()
-> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    let result = frame.write_taint(SlotIdx::ZERO, Taint::Secret);
    check_assert_eq!(
        result,
        Err(CoreError::SlotUninitialized {
            slot: SlotIdx::ZERO
        })
    );
    Ok(())
}

#[test]
fn state_transition_pending_to_running_to_succeeded() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    check_assert_eq!(frame.step_state(StepIdx::new(1)), Ok(StepState::Pending));
    frame
        .mark_running(StepIdx::new(1))
        .map_err(|e| format!("mark_running: {e:?}"))?;
    check_assert_eq!(frame.step_state(StepIdx::new(1)), Ok(StepState::Running));
    frame
        .mark_succeeded(StepIdx::new(1))
        .map_err(|e| format!("mark_succeeded: {e:?}"))?;
    check_assert_eq!(frame.step_state(StepIdx::new(1)), Ok(StepState::Succeeded));
    Ok(())
}

#[test]
fn state_transition_succeeded_terminal_rejects_running() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    frame
        .mark_running(StepIdx::new(0))
        .map_err(|e| format!("mark_running: {e:?}"))?;
    frame
        .mark_succeeded(StepIdx::new(0))
        .map_err(|e| format!("mark_succeeded: {e:?}"))?;
    let result = frame.mark_running(StepIdx::new(0));
    check_assert_eq!(
        result,
        Err(CoreError::InternalInvariantViolation {
            reason: "invalid_state_transition".into()
        })
    );
    Ok(())
}

#[test]
fn state_transition_failed_terminal_rejects_succeeded() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    frame
        .mark_running(StepIdx::new(1))
        .map_err(|e| format!("mark_running: {e:?}"))?;
    frame
        .mark_failed(StepIdx::new(1))
        .map_err(|e| format!("mark_failed: {e:?}"))?;
    let result = frame.mark_succeeded(StepIdx::new(1));
    check_assert_eq!(
        result,
        Err(CoreError::InternalInvariantViolation {
            reason: "invalid_state_transition".into()
        })
    );
    Ok(())
}

#[test]
fn state_transition_cancelled_terminal_rejects_pending() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    frame
        .mark_running(StepIdx::new(2))
        .map_err(|e| format!("mark_running: {e:?}"))?;
    frame
        .mark_cancelled(StepIdx::new(2))
        .map_err(|e| format!("mark_cancelled: {e:?}"))?;
    let result = frame.mark_pending(StepIdx::new(2));
    check_assert_eq!(
        result,
        Err(CoreError::InternalInvariantViolation {
            reason: "invalid_state_transition".into()
        })
    );
    Ok(())
}

#[test]
fn state_transition_idempotent_same_state_is_valid() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    frame
        .mark_running(StepIdx::new(3))
        .map_err(|e| format!("mark_running: {e:?}"))?;
    frame
        .mark_running(StepIdx::new(3))
        .map_err(|e| format!("remark running: {e:?}"))?;
    check_assert_eq!(frame.step_state(StepIdx::new(3)), Ok(StepState::Running));
    Ok(())
}

#[test]
fn state_transition_pending_to_running_via_mark_running() -> Result<(), Box<dyn std::error::Error>>
{
    let mut frame =
        RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1).map_err(|e| format!("frame: {e:?}"))?;
    frame
        .mark_running(StepIdx::new(0))
        .map_err(|e| format!("mark_running: {e:?}"))?;
    check_assert_eq!(frame.step_state(StepIdx::new(0)), Ok(StepState::Running));
    Ok(())
}

#[test]
fn state_transition_pending_to_waiting_is_valid() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame =
        RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1).map_err(|e| format!("frame: {e:?}"))?;
    frame
        .mark_running(StepIdx::new(0))
        .map_err(|e| format!("mark_running: {e:?}"))?;
    frame
        .mark_waiting(StepIdx::new(0))
        .map_err(|e| format!("mark_waiting: {e:?}"))?;
    check_assert_eq!(frame.step_state(StepIdx::new(0)), Ok(StepState::Waiting));
    Ok(())
}

#[test]
fn state_transition_pending_to_asking_is_valid() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame =
        RunFrame::new(RunId::new(1), StepIdx::ZERO, 3, 1).map_err(|e| format!("frame: {e:?}"))?;
    frame
        .mark_running(StepIdx::new(1))
        .map_err(|e| format!("mark_running: {e:?}"))?;
    frame
        .mark_asking(StepIdx::new(1))
        .map_err(|e| format!("mark_asking: {e:?}"))?;
    check_assert_eq!(frame.step_state(StepIdx::new(1)), Ok(StepState::Asking));
    Ok(())
}

#[test]
fn states_snapshot_reflects_mutations() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    check_assert_eq!(
        frame.states_snapshot(),
        vec![
            StepState::Pending,
            StepState::Pending,
            StepState::Pending,
            StepState::Pending,
        ]
    );
    frame
        .mark_running(StepIdx::new(0))
        .map_err(|e| format!("mark_running: {e:?}"))?;
    frame
        .mark_succeeded(StepIdx::new(0))
        .map_err(|e| format!("mark_succeeded: {e:?}"))?;
    check_assert_eq!(
        frame.states_snapshot(),
        vec![
            StepState::Succeeded,
            StepState::Pending,
            StepState::Pending,
            StepState::Pending,
        ]
    );
    Ok(())
}

#[test]
fn slots_snapshot_includes_none_for_uninitialized() -> Result<(), Box<dyn std::error::Error>> {
    let frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    let snap = frame.slots_snapshot();
    check_assert_eq!(snap.len(), 4);
    check_condition!(
        snap.iter().all(|s| s.is_none()),
        "all slots must be None initially"
    );
    Ok(())
}

#[test]
fn slots_snapshot_reflects_write() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    frame
        .write_slot(SlotIdx::ZERO, SlotValue::I64(7))
        .map_err(|e| format!("write: {e:?}"))?;
    frame
        .write_slot(SlotIdx::new(2), SlotValue::Bool(true))
        .map_err(|e| format!("write: {e:?}"))?;
    let snap = frame.slots_snapshot();
    check_assert_eq!(snap.first().copied(), Some(Some(SlotValue::I64(7))));
    check_assert_eq!(snap.get(1).copied(), Some(None));
    check_assert_eq!(snap.get(2).copied(), Some(Some(SlotValue::Bool(true))));
    check_assert_eq!(snap.get(3).copied(), Some(None));
    Ok(())
}

#[test]
fn taint_snapshot_reflects_taint_write() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    frame
        .write_slot_with_taint(SlotIdx::ZERO, SlotValue::I64(1), Taint::Secret)
        .map_err(|e| format!("write_taint: {e:?}"))?;
    frame
        .write_slot(SlotIdx::new(1), SlotValue::Bool(false))
        .map_err(|e| format!("write: {e:?}"))?;
    let taints = frame.taint_snapshot();
    check_assert_eq!(taints.first().copied(), Some(Taint::Secret));
    check_assert_eq!(taints.get(1).copied(), Some(Taint::Clean));
    Ok(())
}

#[test]
fn reinitialize_resets_all_state_preserves_dimensions() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    frame
        .write_slot(SlotIdx::ZERO, SlotValue::I64(10))
        .map_err(|e| format!("write: {e:?}"))?;
    frame
        .mark_running(StepIdx::new(2))
        .map_err(|e| format!("mark_running: {e:?}"))?;
    frame
        .mark_succeeded(StepIdx::new(2))
        .map_err(|e| format!("mark_succeeded: {e:?}"))?;
    frame
        .increment_executed()
        .map_err(|e| format!("increment: {e:?}"))?;

    frame
        .reinitialize(RunId::new(99), StepIdx::ZERO, 4, 4)
        .map_err(|e| format!("reinit: {e:?}"))?;

    check_assert_eq!(frame.run_id(), RunId::new(99));
    check_assert_eq!(frame.pc(), StepIdx::ZERO);
    check_assert_eq!(frame.executed(), 0);
    check_assert_eq!(frame.step_count(), 4);
    check_assert_eq!(frame.slot_count(), 4);

    check_assert_eq!(frame.step_state(StepIdx::new(0)), Ok(StepState::Pending));
    check_assert_eq!(frame.step_state(StepIdx::new(2)), Ok(StepState::Pending));

    check_assert_eq!(
        frame.read_slot(SlotIdx::ZERO),
        Err(CoreError::SlotUninitialized {
            slot: SlotIdx::ZERO
        })
    );
    Ok(())
}

#[test]
fn reinitialize_rejects_dimension_mismatch() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    let result = frame.reinitialize(RunId::new(2), StepIdx::ZERO, 5, 4);
    check_assert_eq!(
        result,
        Err(CoreError::InvalidCompiledWorkflow {
            reason: "frame_dimension_mismatch"
        })
    );
    Ok(())
}

#[test]
fn reinitialize_rejects_zero_step_count() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    let result = frame.reinitialize(RunId::new(2), StepIdx::ZERO, 0, 4);
    check_assert_eq!(
        result,
        Err(CoreError::InvalidCompiledWorkflow {
            reason: "step_count_zero"
        })
    );
    Ok(())
}

#[test]
fn set_pc_oob_returns_invalid_program_counter() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    let result = frame.set_pc(StepIdx::new(999));
    check_assert_eq!(
        result,
        Err(CoreError::InvalidProgramCounter {
            step: StepIdx::new(999)
        })
    );
    check_assert_eq!(frame.pc(), StepIdx::ZERO);
    Ok(())
}

#[test]
fn set_pc_valid_advances_pc() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame =
        RunFrame::new(RunId::new(1), StepIdx::ZERO, 6, 1).map_err(|e| format!("frame: {e:?}"))?;
    frame
        .set_pc(StepIdx::new(3))
        .map_err(|e| format!("set_pc: {e:?}"))?;
    check_assert_eq!(frame.pc(), StepIdx::new(3));
    Ok(())
}

#[test]
fn set_pc_at_max_valid_index_succeeds() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame =
        RunFrame::new(RunId::new(1), StepIdx::ZERO, 5, 1).map_err(|e| format!("frame: {e:?}"))?;
    frame
        .set_pc(StepIdx::new(4))
        .map_err(|e| format!("set_pc: {e:?}"))?;
    check_assert_eq!(frame.pc(), StepIdx::new(4));
    Ok(())
}

#[test]
fn set_pc_at_exact_step_count_is_oob() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame =
        RunFrame::new(RunId::new(1), StepIdx::ZERO, 5, 1).map_err(|e| format!("frame: {e:?}"))?;
    let result = frame.set_pc(StepIdx::new(5));
    check_assert_eq!(
        result,
        Err(CoreError::InvalidProgramCounter {
            step: StepIdx::new(5)
        })
    );
    Ok(())
}

#[test]
fn increment_executed_advances_counter() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    check_assert_eq!(frame.executed(), 0);
    frame
        .increment_executed()
        .map_err(|e| format!("inc1: {e:?}"))?;
    check_assert_eq!(frame.executed(), 1);
    frame
        .increment_executed()
        .map_err(|e| format!("inc2: {e:?}"))?;
    check_assert_eq!(frame.executed(), 2);
    Ok(())
}

#[test]
fn increment_executed_many_times_is_monotonic() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame = make_frame().map_err(|e| format!("frame: {e:?}"))?;
    for expected in 1..=100u64 {
        frame
            .increment_executed()
            .map_err(|e| format!("inc: {e:?}"))?;
        check_assert_eq!(frame.executed(), expected);
    }
    Ok(())
}

#[test]
fn extreme_values_max_slots() -> Result<(), Box<dyn std::error::Error>> {
    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, u16::MAX);
    check_condition!(frame.is_ok());
    let frame = frame.map_err(|e| format!("frame: {e:?}"))?;
    check_assert_eq!(frame.slot_count(), u16::MAX);
    Ok(())
}

#[test]
fn extreme_values_many_steps() -> Result<(), Box<dyn std::error::Error>> {
    let steps: u16 = 10_000;
    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, steps, 2);
    check_condition!(frame.is_ok());
    let frame = frame.map_err(|e| format!("frame: {e:?}"))?;
    check_assert_eq!(frame.step_count(), steps);
    Ok(())
}

#[test]
fn extreme_values_write_read_last_slot() -> Result<(), Box<dyn std::error::Error>> {
    let slot_count: u16 = u16::MAX;
    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, slot_count);
    check_condition!(frame.is_ok());
    let mut frame = frame.map_err(|e| format!("frame: {e:?}"))?;
    let last_slot = SlotIdx::new(slot_count - 1);
    frame
        .write_slot(last_slot, SlotValue::I64(42))
        .map_err(|e| format!("write: {e:?}"))?;
    check_assert_eq!(frame.read_slot(last_slot), Ok(&SlotValue::I64(42)));
    Ok(())
}

#[test]
fn extreme_values_write_read_first_step() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame =
        RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, 1).map_err(|e| format!("frame: {e:?}"))?;
    check_assert_eq!(frame.step_state(StepIdx::ZERO), Ok(StepState::Pending));
    frame
        .mark_running(StepIdx::ZERO)
        .map_err(|e| format!("mark_running: {e:?}"))?;
    check_assert_eq!(frame.step_state(StepIdx::ZERO), Ok(StepState::Running));
    Ok(())
}

#[test]
fn is_valid_transition_pending_to_running_is_true() {
    assert!(is_valid_step_state_transition(
        StepState::Pending,
        StepState::Running
    ));
}

#[test]
fn is_valid_transition_running_to_succeeded_is_true() {
    assert!(is_valid_step_state_transition(
        StepState::Running,
        StepState::Succeeded
    ));
}

#[test]
fn is_valid_transition_same_state_is_true() {
    let states = [
        StepState::Pending,
        StepState::Running,
        StepState::Succeeded,
        StepState::Failed,
        StepState::Skipped,
        StepState::Waiting,
        StepState::Asking,
        StepState::Cancelled,
    ];
    for &s in &states {
        assert!(
            is_valid_step_state_transition(s, s),
            "same-state transition for {s:?} must be true"
        );
    }
}

#[test]
fn is_valid_transition_terminal_rejects_non_same() {
    for &t in &[StepState::Failed, StepState::Cancelled] {
        assert!(
            !is_valid_step_state_transition(t, StepState::Running),
            "{t:?}->Running must be false"
        );
        assert!(
            !is_valid_step_state_transition(t, StepState::Pending),
            "{t:?}->Pending must be false"
        );
    }
    assert!(!is_valid_step_state_transition(
        StepState::Succeeded,
        StepState::Running
    ));
    assert!(is_valid_step_state_transition(
        StepState::Succeeded,
        StepState::Pending
    ));
}

fn arb_slot_value() -> impl Strategy<Value = SlotValue> {
    prop_oneof![
        Just(SlotValue::Null),
        Just(SlotValue::Bool(true)),
        Just(SlotValue::Bool(false)),
        any::<i64>().prop_map(SlotValue::I64),
        (0u32..=u32::MAX).prop_map(|v| SlotValue::Symbol(SymbolId::new(v))),
        (0u32..=u32::MAX).prop_map(|v| SlotValue::List(ListId::new(v))),
        (0u32..=u32::MAX).prop_map(|v| SlotValue::Object(ObjectId::new(v))),
    ]
}

proptest! {
    #[test]
    fn proptest_write_then_read_matches(value in arb_slot_value()) {
        let mut frame = make_frame_with(1)?;
        frame.write_slot(SlotIdx::ZERO, value)?;
        let read = frame.read_slot(SlotIdx::ZERO)?;
        prop_assert_eq!(read, &value);
    }

    #[test]
    fn proptest_overwrite_then_read_returns_last(
        first in arb_slot_value(),
        second in arb_slot_value(),
    ) {
        let mut frame = make_frame_with(1)?;
        frame.write_slot(SlotIdx::ZERO, first)?;
        frame.write_slot(SlotIdx::ZERO, second)?;
        let read = frame.read_slot(SlotIdx::ZERO)?;
        prop_assert_eq!(read, &second);
    }

    #[test]
    fn proptest_two_slots_independent(
        a in arb_slot_value(),
        b in arb_slot_value(),
    ) {
        let mut frame = make_frame_with(2)?;
        frame.write_slot(SlotIdx::ZERO, a)?;
        frame.write_slot(SlotIdx::new(1), b)?;
        let read_a = frame.read_slot(SlotIdx::ZERO)?;
        let read_b = frame.read_slot(SlotIdx::new(1))?;
        prop_assert_eq!(read_a, &a);
        prop_assert_eq!(read_b, &b);
    }

    #[test]
    fn proptest_independent_frames_do_not_interfere(
        val_a in arb_slot_value(),
        val_b in arb_slot_value(),
    ) {
        let mut frame_a = make_frame_with(1)?;
        let mut frame_b = make_frame_with(1)?;

        frame_a.write_slot(SlotIdx::ZERO, val_a)?;
        frame_b.write_slot(SlotIdx::ZERO, val_b)?;

        let read_a = frame_a.read_slot(SlotIdx::ZERO)?;
        let read_b = frame_b.read_slot(SlotIdx::ZERO)?;

        prop_assert_eq!(read_a, &val_a);
        prop_assert_eq!(read_b, &val_b);
    }

    #[test]
    fn proptest_taint_write_then_read_matches(
        value in arb_slot_value(),
    ) {
        let mut frame = make_frame_with(1)?;
        frame.write_slot_with_taint(SlotIdx::ZERO, value, Taint::Secret)?;
        let taint = frame.read_taint(SlotIdx::ZERO)?;
        prop_assert_eq!(taint, Taint::Secret);
    }
}

#[test]
fn all_step_state_variants_are_reachable() -> Result<(), Box<dyn std::error::Error>> {
    let mut frame =
        RunFrame::new(RunId::new(1), StepIdx::ZERO, 8, 1).map_err(|e| format!("frame: {e:?}"))?;

    frame
        .mark_running(StepIdx::new(0))
        .map_err(|e| format!("r: {e:?}"))?;
    check_assert_eq!(frame.step_state(StepIdx::new(0)), Ok(StepState::Running));

    frame
        .mark_running(StepIdx::new(1))
        .map_err(|e| format!("r: {e:?}"))?;
    frame
        .mark_succeeded(StepIdx::new(1))
        .map_err(|e| format!("s: {e:?}"))?;
    check_assert_eq!(frame.step_state(StepIdx::new(1)), Ok(StepState::Succeeded));

    frame
        .mark_running(StepIdx::new(2))
        .map_err(|e| format!("r: {e:?}"))?;
    frame
        .mark_failed(StepIdx::new(2))
        .map_err(|e| format!("f: {e:?}"))?;
    check_assert_eq!(frame.step_state(StepIdx::new(2)), Ok(StepState::Failed));

    frame
        .mark_running(StepIdx::new(3))
        .map_err(|e| format!("r: {e:?}"))?;
    frame
        .mark_skipped(StepIdx::new(3))
        .map_err(|e| format!("k: {e:?}"))?;
    check_assert_eq!(frame.step_state(StepIdx::new(3)), Ok(StepState::Skipped));

    frame
        .mark_running(StepIdx::new(4))
        .map_err(|e| format!("r: {e:?}"))?;
    frame
        .mark_waiting(StepIdx::new(4))
        .map_err(|e| format!("w: {e:?}"))?;
    check_assert_eq!(frame.step_state(StepIdx::new(4)), Ok(StepState::Waiting));

    frame
        .mark_running(StepIdx::new(5))
        .map_err(|e| format!("r: {e:?}"))?;
    frame
        .mark_asking(StepIdx::new(5))
        .map_err(|e| format!("a: {e:?}"))?;
    check_assert_eq!(frame.step_state(StepIdx::new(5)), Ok(StepState::Asking));

    frame
        .mark_running(StepIdx::new(6))
        .map_err(|e| format!("r: {e:?}"))?;
    frame
        .mark_cancelled(StepIdx::new(6))
        .map_err(|e| format!("c: {e:?}"))?;
    check_assert_eq!(frame.step_state(StepIdx::new(6)), Ok(StepState::Cancelled));

    check_assert_eq!(frame.step_state(StepIdx::new(7)), Ok(StepState::Pending));
    Ok(())
}
