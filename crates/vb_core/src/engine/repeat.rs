#![forbid(unsafe_code)]

use crate::{EngineError, RunFrame, SlotIdx, SlotValue, StepIdx};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatFlow {
    Forward(StepIdx),
    Body(StepIdx),
}

const REPEAT_SHIFT: u32 = 32;

pub fn encode_repeat_state(max_attempts: u16, current_attempt: u16) -> Result<i64, EngineError> {
    if max_attempts == 0 || current_attempt > max_attempts {
        return Err(invalid_repeat_state());
    }
    let Some(high) = i64::from(max_attempts).checked_shl(REPEAT_SHIFT) else {
        return Err(EngineError::InternalInvariantViolation {
            reason: "repeat_state_encode_overflow".into(),
        });
    };
    let Some(packed) = high.checked_add(i64::from(current_attempt)) else {
        return Err(EngineError::InternalInvariantViolation {
            reason: "repeat_state_encode_overflow".into(),
        });
    };
    Ok(packed)
}

pub fn decode_repeat_state(packed: i64) -> Result<(u16, u16), EngineError> {
    let Ok(bits) = u64::try_from(packed) else {
        return Err(invalid_repeat_state());
    };
    let max_bits = bits >> REPEAT_SHIFT;
    let low_bits = bits & 0xFFFF;
    if bits & 0xFFFF_0000 != 0 {
        return Err(invalid_repeat_state());
    }
    let Ok(max_attempts) = u16::try_from(max_bits) else {
        return Err(invalid_repeat_state());
    };
    let Ok(current_attempt) = u16::try_from(low_bits) else {
        return Err(invalid_repeat_state());
    };
    if max_attempts == 0 || current_attempt > max_attempts {
        return Err(invalid_repeat_state());
    }
    Ok((max_attempts, current_attempt))
}

pub fn repeat_start(
    run: &mut RunFrame,
    max_attempts: u16,
    body: StepIdx,
    output: Option<SlotIdx>,
) -> Result<RepeatFlow, EngineError> {
    let output = output.ok_or_else(|| EngineError::MissingOutputSlot { step: run.pc() })?;
    let state = encode_repeat_state(max_attempts, 0)?;
    run.write_slot(output, SlotValue::I64(state))?;
    Ok(RepeatFlow::Forward(body))
}

pub fn repeat_attempt(
    run: &mut RunFrame,
    attempt_slot: SlotIdx,
    body: StepIdx,
) -> Result<RepeatFlow, EngineError> {
    let packed = expect_i64(*run.read_slot(attempt_slot)?)?;
    let _state = decode_repeat_state(packed)?;
    Ok(RepeatFlow::Body(body))
}

pub fn repeat_check(
    run: &mut RunFrame,
    attempt_slot: SlotIdx,
    done: StepIdx,
    next: Option<StepIdx>,
    step: StepIdx,
) -> Result<RepeatFlow, EngineError> {
    let packed = expect_i64(*run.read_slot(attempt_slot)?)?;
    let (maximum, current) = decode_repeat_state(packed)?;
    let following = current.saturating_add(1);
    let updated = encode_repeat_state(maximum, following)?;
    run.write_slot(attempt_slot, SlotValue::I64(updated))?;
    if following >= maximum {
        Ok(RepeatFlow::Forward(done))
    } else {
        let Some(body) = next else {
            return Err(EngineError::MissingNextStep { step });
        };
        Ok(RepeatFlow::Body(body))
    }
}

pub fn repeat_finish(
    run: &mut RunFrame,
    result: SlotIdx,
    output: Option<SlotIdx>,
    next: Option<StepIdx>,
    step: StepIdx,
) -> Result<RepeatFlow, EngineError> {
    let value = *run.read_slot(result)?;
    let taint = run.read_taint(result)?;
    let Some(output) = output else {
        return Err(EngineError::MissingOutputSlot { step });
    };
    run.write_slot_with_taint(output, value, taint)?;
    let Some(target) = next else {
        return Err(EngineError::MissingNextStep { step });
    };
    Ok(RepeatFlow::Forward(target))
}

fn expect_i64(value: SlotValue) -> Result<i64, EngineError> {
    match value {
        SlotValue::I64(value) => Ok(value),
        other => Err(EngineError::TypeMismatch {
            expected: "number",
            found: other.type_name(),
        }),
    }
}

fn invalid_repeat_state() -> EngineError {
    EngineError::InternalInvariantViolation {
        reason: "invalid_repeat_state".into(),
    }
}

#[cfg(test)]
mod packed_properties {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn repeat_wire_fields(limit: u16, attempt: u16, raw: i64) {
            let base = 4_294_967_296_i64;
            let [limit_hi, limit_lo] = limit.to_be_bytes();
            let [attempt_hi, attempt_lo] = attempt.to_be_bytes();
            let packed = i64::from_be_bytes([0, 0, limit_hi, limit_lo, 0, 0, attempt_hi, attempt_lo]);
            let expected = (limit != 0 && attempt <= limit).then_some(packed);
            prop_assert_eq!(encode_repeat_state(limit, attempt).ok(), expected);
            for value in [packed, raw, packed | 65_536, base, 0] {
                let fields = u16::try_from(value / base).ok().zip(u16::try_from(value % base).ok());
                let valid = fields.filter(|&(max, used)| max >= 1 && used <= max);
                prop_assert_eq!(decode_repeat_state(value).ok(), valid);
            }
        }
    }
}
