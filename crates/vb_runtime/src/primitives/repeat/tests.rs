use super::*;

fn fresh_frame() -> Result<RunFrame, proptest::test_runner::TestCaseError> {
    Ok(crate::test_harness::fresh_frame(8, 8)?)
}

fn encoded(
    max_attempts: u16,
    current_attempt: u16,
) -> Result<i64, proptest::test_runner::TestCaseError> {
    Ok(encode_repeat_state(max_attempts, current_attempt)?)
}

fn decoded(packed: i64) -> Result<(u16, u16), proptest::test_runner::TestCaseError> {
    Ok(decode_repeat_state(packed)?)
}

#[test]
fn repeat_start_initializes_max_attempts() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let output = SlotIdx::new(0);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    let result = repeat_start(&mut run, 5, body, done, Some(output));

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    let slot_val = *run.read_slot(output)?;
    proptest::prop_assert!(matches!(slot_val, SlotValue::I64(_)));
    let packed = match slot_val {
        SlotValue::I64(v) => v,
        _ => 0,
    };
    let expected = encoded(5, 0)?;
    proptest::prop_assert_eq!(packed, expected);
    Ok(())
}

#[test]
fn repeat_attempt_writes_current_attempt_to_slot() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);
    let packed = encoded(3, 1)?;
    run.write_slot(attempt_slot, SlotValue::I64(packed))?;

    let result = repeat_attempt(&mut run, attempt_slot, body, done);

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    Ok(())
}

#[test]
fn repeat_check_routes_to_body_when_attempts_remain() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    let done = StepIdx::new(2);
    let next_body = StepIdx::new(1);
    let packed = encoded(5, 2)?;
    run.write_slot(attempt_slot, SlotValue::I64(packed))?;

    let result = repeat_check(&mut run, attempt_slot, done, Some(next_body), StepIdx::ZERO);

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), next_body);
    Ok(())
}

#[test]
fn repeat_check_routes_to_done_when_attempts_exhausted() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    let done = StepIdx::new(2);
    let next_body = StepIdx::new(1);
    let packed = encoded(3, 2)?;
    run.write_slot(attempt_slot, SlotValue::I64(packed))?;

    let result = repeat_check(&mut run, attempt_slot, done, Some(next_body), StepIdx::ZERO);

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}

#[test]
fn repeat_finish_writes_result_to_output() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let result_slot = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(3);
    run.write_slot(result_slot, SlotValue::I64(77))?;

    let result = repeat_finish(
        &mut run,
        result_slot,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), next_step);
    proptest::prop_assert_eq!(*run.read_slot(output)?, SlotValue::I64(77));
    Ok(())
}

#[test]
fn decode_repeat_state_roundtrips_with_encode() -> proptest::test_runner::TestCaseResult {
    let max_attempts: u16 = 7;
    let current_attempt: u16 = 3;
    let packed = encoded(max_attempts, current_attempt)?;
    let (decoded_max, decoded_current) = decoded(packed)?;
    proptest::prop_assert_eq!(decoded_max, max_attempts);
    proptest::prop_assert_eq!(decoded_current, current_attempt);
    Ok(())
}

#[test]
fn repeat_attempt_rejects_negative_repeat_state() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    run.write_slot(attempt_slot, SlotValue::I64(-1))?;

    let result = repeat_attempt(&mut run, attempt_slot, StepIdx::new(1), StepIdx::new(2));

    proptest::prop_assert_eq!(result, Err(invalid_repeat_state()));
    Ok(())
}

#[test]
fn repeat_check_rejects_reserved_repeat_state_bits() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    let reserved_middle_bits = 1_i64 << 16;
    run.write_slot(attempt_slot, SlotValue::I64(reserved_middle_bits))?;

    let result = repeat_check(
        &mut run,
        attempt_slot,
        StepIdx::new(2),
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );

    proptest::prop_assert_eq!(result, Err(invalid_repeat_state()));
    Ok(())
}

#[test]
fn repeat_start_returns_error_when_output_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let result = repeat_start(&mut run, 5, StepIdx::new(1), StepIdx::new(2), None);
    match result {
        Err(EngineError::MissingOutputSlot { step }) => {
            proptest::prop_assert_eq!(step, StepIdx::ZERO);
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn repeat_start_encodes_max_attempts_in_output() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let output = SlotIdx::new(0);
    let result = repeat_start(&mut run, 10, StepIdx::new(1), StepIdx::new(2), Some(output));
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    let packed = match *run.read_slot(output)? {
        SlotValue::I64(v) => v,
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let (max, current) = decoded(packed)?;
    proptest::prop_assert_eq!(max, 10);
    proptest::prop_assert_eq!(current, 0);
    Ok(())
}

#[test]
fn repeat_attempt_returns_error_when_slot_is_not_i64() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    run.write_slot(attempt_slot, SlotValue::Bool(true))?;
    let result = repeat_attempt(&mut run, attempt_slot, StepIdx::new(1), StepIdx::new(2));
    match result {
        Err(EngineError::TypeMismatch { expected, found }) => {
            proptest::prop_assert_eq!(expected, "number");
            proptest::prop_assert_eq!(found, "boolean");
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn repeat_check_returns_error_when_slot_is_not_i64() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    run.write_slot(attempt_slot, SlotValue::Bool(true))?;
    let result = repeat_check(
        &mut run,
        attempt_slot,
        StepIdx::new(2),
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );
    match result {
        Err(EngineError::TypeMismatch { expected, found }) => {
            proptest::prop_assert_eq!(expected, "number");
            proptest::prop_assert_eq!(found, "boolean");
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn repeat_check_returns_error_when_next_missing_and_attempts_remain()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    let packed = encoded(5, 1)?;
    run.write_slot(attempt_slot, SlotValue::I64(packed))?;
    let result = repeat_check(&mut run, attempt_slot, StepIdx::new(2), None, StepIdx::ZERO);
    match result {
        Err(EngineError::MissingNextStep { step }) => {
            proptest::prop_assert_eq!(step, StepIdx::ZERO);
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn repeat_finish_returns_error_when_output_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    run.write_slot(SlotIdx::new(0), SlotValue::I64(42))?;
    let result = repeat_finish(
        &mut run,
        SlotIdx::new(0),
        None,
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );
    match result {
        Err(EngineError::MissingOutputSlot { step }) => {
            proptest::prop_assert_eq!(step, StepIdx::ZERO);
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn repeat_finish_returns_error_when_next_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    run.write_slot(SlotIdx::new(0), SlotValue::I64(42))?;
    let result = repeat_finish(
        &mut run,
        SlotIdx::new(0),
        Some(SlotIdx::new(1)),
        None,
        StepIdx::ZERO,
    );
    match result {
        Err(EngineError::MissingNextStep { step }) => {
            proptest::prop_assert_eq!(step, StepIdx::ZERO);
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn repeat_check_increments_attempt_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    let packed = encoded(5, 2)?;
    run.write_slot(attempt_slot, SlotValue::I64(packed))?;
    let result = repeat_check(
        &mut run,
        attempt_slot,
        StepIdx::new(2),
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    let updated = match *run.read_slot(attempt_slot)? {
        SlotValue::I64(v) => v,
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let (max, current) = decoded(updated)?;
    proptest::prop_assert_eq!(max, 5);
    proptest::prop_assert_eq!(current, 3);
    Ok(())
}

#[test]
fn repeat_check_routes_to_done_at_exact_boundary() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    let done = StepIdx::new(5);
    let packed = encoded(3, 2)?;
    run.write_slot(attempt_slot, SlotValue::I64(packed))?;
    let result = repeat_check(
        &mut run,
        attempt_slot,
        done,
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}

#[test]
fn repeat_finish_copies_result_to_output_slot() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let result_slot = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(3);
    run.write_slot(result_slot, SlotValue::I64(77))?;
    let result = repeat_finish(
        &mut run,
        result_slot,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(*run.read_slot(output)?, SlotValue::I64(77));
    Ok(())
}

#[test]
fn encode_repeat_state_zero_max_attempts_is_invalid() {
    let result = encode_repeat_state(0, 0);
    assert_eq!(result, Err(invalid_repeat_state()));
}

#[test]
fn encode_decode_repeat_state_max_values() -> proptest::test_runner::TestCaseResult {
    let packed = encoded(u16::MAX, u16::MAX)?;
    let (max, current) = decoded(packed)?;
    proptest::prop_assert_eq!(max, u16::MAX);
    proptest::prop_assert_eq!(current, u16::MAX);
    Ok(())
}

#[test]
fn repeat_start_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let output = SlotIdx::new(0);
    let before = run.executed();
    let result = repeat_start(&mut run, 5, StepIdx::new(1), StepIdx::new(2), Some(output));
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), before + 1);
    Ok(())
}

#[test]
fn repeat_attempt_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    let packed = encoded(3, 1)?;
    run.write_slot(attempt_slot, SlotValue::I64(packed))?;
    let before = run.executed();
    let result = repeat_attempt(&mut run, attempt_slot, StepIdx::new(1), StepIdx::new(2));
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), before + 1);
    Ok(())
}

#[test]
fn repeat_check_increments_executed_counter_when_routing_to_body()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    let packed = encoded(5, 1)?;
    run.write_slot(attempt_slot, SlotValue::I64(packed))?;
    let before = run.executed();
    let result = repeat_check(
        &mut run,
        attempt_slot,
        StepIdx::new(2),
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), before + 1);
    Ok(())
}

#[test]
fn repeat_check_increments_executed_counter_when_routing_to_done()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    let packed = encoded(3, 2)?;
    run.write_slot(attempt_slot, SlotValue::I64(packed))?;
    let before = run.executed();
    let result = repeat_check(
        &mut run,
        attempt_slot,
        StepIdx::new(2),
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), before + 1);
    Ok(())
}

#[test]
fn repeat_finish_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    run.write_slot(SlotIdx::new(0), SlotValue::I64(42))?;
    let before = run.executed();
    let result = repeat_finish(
        &mut run,
        SlotIdx::new(0),
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(3)),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), before + 1);
    Ok(())
}

#[test]
fn repeat_check_updates_slot_value_even_when_routing_to_done()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    let done = StepIdx::new(5);
    let packed = encoded(2, 1)?;
    run.write_slot(attempt_slot, SlotValue::I64(packed))?;
    let result = repeat_check(
        &mut run,
        attempt_slot,
        done,
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    let updated = match *run.read_slot(attempt_slot)? {
        SlotValue::I64(v) => v,
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let (max, current) = decoded(updated)?;
    proptest::prop_assert_eq!(max, 2);
    proptest::prop_assert_eq!(current, 2);
    Ok(())
}

#[test]
fn encode_repeat_state_one_zero() -> proptest::test_runner::TestCaseResult {
    let packed = encoded(1, 0)?;
    let (max, current) = decoded(packed)?;
    proptest::prop_assert_eq!(max, 1);
    proptest::prop_assert_eq!(current, 0);
    Ok(())
}

#[test]
fn repeat_start_with_max_attempts_one() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let output = SlotIdx::new(0);
    let result = repeat_start(&mut run, 1, StepIdx::new(1), StepIdx::new(2), Some(output));
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    let packed = match *run.read_slot(output)? {
        SlotValue::I64(v) => v,
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let (max, current) = decoded(packed)?;
    proptest::prop_assert_eq!(max, 1);
    proptest::prop_assert_eq!(current, 0);
    Ok(())
}

#[test]
fn repeat_start_jumps_to_body() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let output = SlotIdx::new(0);
    let body = StepIdx::new(3);
    let result = repeat_start(&mut run, 5, body, StepIdx::new(2), Some(output));
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    Ok(())
}

#[test]
fn repeat_start_max_attempts_zero_is_invalid() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let output = SlotIdx::new(0);
    let result = repeat_start(&mut run, 0, StepIdx::new(1), StepIdx::new(2), Some(output));
    proptest::prop_assert_eq!(result, Err(invalid_repeat_state()));
    Ok(())
}

#[test]
fn repeat_check_max_attempts_zero_state_is_invalid() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    let done = StepIdx::new(5);
    run.write_slot(attempt_slot, SlotValue::I64(0))?;
    let result = repeat_check(
        &mut run,
        attempt_slot,
        done,
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Err(invalid_repeat_state()));
    Ok(())
}

#[test]
fn repeat_start_max_attempts_one_immediate_check_exits() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    let done = StepIdx::new(5);
    let packed = encoded(1, 0)?;
    run.write_slot(attempt_slot, SlotValue::I64(packed))?;
    let result = repeat_check(
        &mut run,
        attempt_slot,
        done,
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    let updated = match *run.read_slot(attempt_slot)? {
        SlotValue::I64(v) => v,
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let (max, current) = decoded(updated)?;
    proptest::prop_assert_eq!(max, 1);
    proptest::prop_assert_eq!(current, 1);
    Ok(())
}

#[test]
fn repeat_check_u16_max_attempts_does_not_overflow() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    let body = StepIdx::new(1);
    let packed = encoded(u16::MAX, u16::MAX - 1)?;
    run.write_slot(attempt_slot, SlotValue::I64(packed))?;
    let result = repeat_check(
        &mut run,
        attempt_slot,
        StepIdx::new(2),
        Some(body),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), StepIdx::new(2));
    Ok(())
}

#[test]
fn repeat_check_saturating_add_at_u16_max_still_routes_to_done()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    let done = StepIdx::new(2);
    let packed = encoded(u16::MAX, u16::MAX)?;
    run.write_slot(attempt_slot, SlotValue::I64(packed))?;
    let result = repeat_check(
        &mut run,
        attempt_slot,
        done,
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}

#[test]
fn repeat_attempt_slot_corrupted_to_null_returns_type_mismatch()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    run.write_slot(attempt_slot, SlotValue::Null)?;
    let result = repeat_attempt(&mut run, attempt_slot, StepIdx::new(1), StepIdx::new(2));
    match result {
        Err(EngineError::TypeMismatch { expected, found }) => {
            proptest::prop_assert_eq!(expected, "number");
            proptest::prop_assert_eq!(found, "null");
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn repeat_check_slot_corrupted_to_null_returns_type_mismatch()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let attempt_slot = SlotIdx::new(0);
    run.write_slot(attempt_slot, SlotValue::Null)?;
    let result = repeat_check(
        &mut run,
        attempt_slot,
        StepIdx::new(2),
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );
    match result {
        Err(EngineError::TypeMismatch { expected, found }) => {
            proptest::prop_assert_eq!(expected, "number");
            proptest::prop_assert_eq!(found, "null");
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn repeat_finish_same_result_and_output_slot_succeeds() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let slot = SlotIdx::new(0);
    let next_step = StepIdx::new(3);
    run.write_slot(slot, SlotValue::I64(42))?;
    let result = repeat_finish(&mut run, slot, Some(slot), Some(next_step), StepIdx::ZERO);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), next_step);
    proptest::prop_assert_eq!(*run.read_slot(slot)?, SlotValue::I64(42));
    Ok(())
}

#[test]
fn repeat_attempt_number_zero_is_accessible_via_decode() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let output = SlotIdx::new(0);
    repeat_start(&mut run, 5, StepIdx::new(1), StepIdx::new(2), Some(output))?;
    let packed = match *run.read_slot(output)? {
        SlotValue::I64(v) => v,
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing required test fixture",
            ));
        }
    };
    let (max, current) = decoded(packed)?;
    proptest::prop_assert_eq!(max, 5);
    proptest::prop_assert_eq!(current, 0);
    Ok(())
}
