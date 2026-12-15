#![cfg(test)]
#![forbid(unsafe_code)]

use super::part_12::checked_step_offset;
use crate::CompileError;
use proptest::prelude::*;
use vb_core::ids::StepIdx;

fn boundary_u16_strategy() -> impl Strategy<Value = u16> {
    prop_oneof![
        Just(u16::MAX - 3),
        Just(u16::MAX - 2),
        Just(u16::MAX - 1),
        Just(u16::MAX),
    ]
}

fn collect_offset_strategy() -> impl Strategy<Value = u16> {
    prop_oneof![Just(1), Just(2), Just(3)]
}

proptest! {
    #[test]
    fn proptest_step_offset_boundary(id in boundary_u16_strategy(), offset in collect_offset_strategy()) {
        let result = checked_step_offset(
            StepIdx::new(id),
            offset,
            "test",
            "field",
        );

        let expected_sum = u32::from(id).saturating_add(u32::from(offset));

        if expected_sum <= u32::from(u16::MAX) {
            prop_assert!(result.is_ok(), "id + offset should succeed when <= u16::MAX");
            let new_id = result?;
            prop_assert_eq!(u32::from(new_id.get()), expected_sum, "new_id = id + offset");
        } else {
            prop_assert!(result.is_err(), "id + offset should error when > u16::MAX");
        }
    }
}

proptest! {
    #[test]
    fn proptest_step_offset_overflow(id in boundary_u16_strategy(), offset in collect_offset_strategy()) {
        let result = checked_step_offset(
            StepIdx::new(id),
            offset,
            "test",
            "done",
        );

        let sum = u32::from(id).saturating_add(u32::from(offset));

        if sum > u32::from(u16::MAX) {
            prop_assert!(result.is_err(), "overflow must return error");

            let Err(err) = result else {
            return Err(proptest::test_runner::TestCaseError::fail("expected a lowering error"));
        };
            prop_assert!(
                matches!(err, CompileError::PrimitiveLoweringLimitExceeded { .. }),
                "error is PrimitiveLoweringLimitExceeded"
            );
        }
    }

    #[test]
    fn proptest_step_offset_max_minus_3(_unit in Just(())) {
        let id = u16::MAX - 3;
        let offset: u16 = 3;

        let result = checked_step_offset(
            StepIdx::new(id),
            offset,
            "test",
            "done",
        );

        prop_assert!(result.is_ok(), "id=u16::MAX-3, offset=3 should succeed");
        prop_assert_eq!(result?.get(), u16::MAX, "result = u16::MAX");
    }

    #[test]
    fn proptest_step_offset_max_overflows(offset in collect_offset_strategy()) {
        let result = checked_step_offset(
            StepIdx::new(u16::MAX),
            offset,
            "test",
            "done",
        );

        prop_assert!(result.is_err(), "u16::MAX + offset must error");
    }
}
