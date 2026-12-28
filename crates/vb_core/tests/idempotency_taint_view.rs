use vb_core::action::{IdempotencyViolation, validate_idempotency_key_ingredients};
use vb_core::{RunFrame, RunId, SlotIdx, SlotValue, StepIdx, Taint};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn frame() -> TestResult<RunFrame> {
    let mut frame = RunFrame::new(RunId::new(98), StepIdx::new(1), 3, 5)?;
    frame.mark_succeeded(StepIdx::ZERO)?;
    frame.mark_running(StepIdx::new(1))?;
    frame.increment_executed()?;
    frame.set_max_parallel_in_flight(7);
    frame.add_parallel_in_flight(2)?;
    [
        Taint::Clean,
        Taint::Secret,
        Taint::Random,
        Taint::TimeDependent,
    ]
    .into_iter()
    .zip(0_u16..)
    .try_for_each(|(taint, raw)| {
        frame.write_slot_with_taint(SlotIdx::new(raw), SlotValue::I64(42), taint)
    })?;
    Ok(frame)
}

fn check(frame: &RunFrame, slots: &[u16], expected: Result<(), IdempotencyViolation>) {
    let before = frame.checkpoint_v1();
    let keys: Vec<_> = slots.iter().copied().map(SlotIdx::new).collect();
    assert_eq!(validate_idempotency_key_ingredients(&keys, frame), expected);
    assert_eq!(frame.checkpoint_v1(), before);
}

#[test]
fn public_idempotency_preserves_all_taint_outcomes() -> TestResult {
    let mut frame = frame()?;
    [
        (Taint::Clean, Ok(())),
        (Taint::Secret, Err(IdempotencyViolation::SecretInKey(0))),
        (
            Taint::DerivedFromSecret,
            Err(IdempotencyViolation::SecretInKey(0)),
        ),
        (Taint::Random, Err(IdempotencyViolation::RandomInKey(0))),
        (
            Taint::TimeDependent,
            Err(IdempotencyViolation::TimeInKey(0)),
        ),
    ]
    .into_iter()
    .try_for_each(|(taint, expected)| -> TestResult {
        frame.write_slot_with_taint(SlotIdx::ZERO, SlotValue::Null, taint)?;
        check(&frame, &[0], expected);
        Ok(())
    })
}

#[test]
fn public_idempotency_reports_first_invalid_ingredient_and_exact_index() -> TestResult {
    let frame = frame()?;
    [
        (vec![0, 0], Ok(())),
        (vec![0, 1, 2], Err(IdempotencyViolation::SecretInKey(1))),
        (vec![2, 1], Err(IdempotencyViolation::RandomInKey(2))),
        (vec![3, 2], Err(IdempotencyViolation::TimeInKey(3))),
        (vec![4, 1], Err(IdempotencyViolation::UnavailableKeySlot(4))),
        (vec![1, 4], Err(IdempotencyViolation::SecretInKey(1))),
        (
            vec![u16::MAX, 1],
            Err(IdempotencyViolation::UnavailableKeySlot(u32::from(
                u16::MAX,
            ))),
        ),
        (vec![1, u16::MAX], Err(IdempotencyViolation::SecretInKey(1))),
    ]
    .into_iter()
    .for_each(|(slots, expected)| check(&frame, &slots, expected));
    Ok(())
}
