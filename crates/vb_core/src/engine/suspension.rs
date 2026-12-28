use crate::workflow::CompiledNodeKind;
use crate::{CoreResult, EngineError, RunFrame, SlotIdx, SlotValue};

pub fn validate_ask_inputs(
    frame: &RunFrame,
    prompt: SlotIdx,
    timeout: Option<SlotIdx>,
) -> CoreResult<()> {
    validate_prompt(*frame.read_slot(prompt)?)?;
    if let Some(timeout) = timeout {
        validate_numeric(*frame.read_slot(timeout)?, "timeout")?;
    }
    Ok(())
}

pub fn validate_numeric(value: SlotValue, expected: &'static str) -> CoreResult<()> {
    if super::operand_policy::numeric(
        matches!(value, SlotValue::I64(_)),
        matches!(value, SlotValue::F64(_)),
    ) {
        Ok(())
    } else {
        Err(EngineError::TypeMismatch {
            expected,
            found: value.type_name(),
        })
    }
}

/// The operand check the engine makes before a step suspends. Other nodes pass.
///
/// # Errors
/// Returns the failure the engine reports for the operand.
pub fn validate_suspension_inputs(frame: &RunFrame, kind: &CompiledNodeKind) -> CoreResult<()> {
    match *kind {
        CompiledNodeKind::Ask {
            prompt,
            timeout_slot,
        } => validate_ask_inputs(frame, prompt, timeout_slot.slot()),
        CompiledNodeKind::WaitUntil { deadline_slot } => {
            validate_numeric(*frame.read_slot(deadline_slot)?, "deadline")
        }
        CompiledNodeKind::WaitEvent {
            event,
            timeout_slot,
        } => {
            validate_numeric(*frame.read_slot(event)?, "event")?;
            match timeout_slot.slot() {
                Some(slot) => validate_numeric(*frame.read_slot(slot)?, "timeout"),
                None => Ok(()),
            }
        }
        _ => Ok(()),
    }
}

fn validate_prompt(value: SlotValue) -> CoreResult<()> {
    if super::operand_policy::prompt(matches!(value, SlotValue::Bool(_))) {
        Ok(())
    } else {
        Err(EngineError::TypeMismatch {
            expected: "prompt",
            found: value.type_name(),
        })
    }
}

#[cfg(test)]
mod tests;
