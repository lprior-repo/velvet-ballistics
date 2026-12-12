#![forbid(unsafe_code)]

use vb_core::errors::{CoreError, EngineError};
use vb_core::frame::RunFrame;
use vb_core::ids::SlotIdx;
use vb_core::value::SlotValue;

use crate::engine::types::{RuntimeEngineError, RuntimeEngineResult};

pub(super) fn read_attempt_from_slot(
    run: &RunFrame,
    slot: SlotIdx,
) -> RuntimeEngineResult<Option<u16>> {
    match run.read_slot(slot) {
        Ok(value) => match *value {
            SlotValue::I64(v) => u16::try_from(v).map(Some).map_err(|_| {
                RuntimeEngineError::Core(EngineError::TypeMismatch {
                    expected: "non-negative u16 attempt count",
                    found: "out-of-range i64",
                })
            }),
            _ => Err(RuntimeEngineError::Core(EngineError::TypeMismatch {
                expected: "number",
                found: value.type_name(),
            })),
        },
        Err(CoreError::SlotUninitialized { .. }) => Ok(None),
        Err(e) => Err(RuntimeEngineError::Core(e)),
    }
}
