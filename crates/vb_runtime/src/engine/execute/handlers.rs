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

#[cfg(test)]
proptest::proptest! {
    #[test]
    fn attempt_slot_domain(raw: i64, valid: u16) {
        let mut run = crate::test_harness::fresh_frame(1, 1)?;
        let slot = SlotIdx::new(0);
        proptest::prop_assert_eq!(read_attempt_from_slot(&run, slot).ok(), Some(None));
        for n in [raw, i64::from(valid), -1, 65536] {
            run.write_slot(slot, SlotValue::I64(n))?;
            let actual = read_attempt_from_slot(&run, slot);
            proptest::prop_assert_eq!(actual.is_ok(), (0..=65535).contains(&n));
            proptest::prop_assert_eq!(actual.ok().flatten().map(i64::from), (0..=65535).contains(&n).then_some(n));
        }
    }
}
