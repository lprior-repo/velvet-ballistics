#![forbid(unsafe_code)]

use vb_core::ids::{SlotIdx, StepIdx};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AnswerTarget {
    Step(StepIdx),
    Slot(SlotIdx),
}

pub(crate) fn answer_target_from_ticket(ticket: u64) -> Option<AnswerTarget> {
    use super::answer_ticket::{self, Target};
    match answer_ticket::decode(ticket)? {
        Target::Step(n) => Some(AnswerTarget::Step(StepIdx::new(u16::try_from(n).ok()?))),
        Target::Slot(n) => Some(AnswerTarget::Slot(SlotIdx::new(u16::try_from(n).ok()?))),
    }
}

pub fn payload_len(len: usize) -> u32 {
    u32::try_from(len).map_or(u32::MAX, |value| value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_len_zero() {
        assert_eq!(payload_len(0), 0);
    }

    #[test]
    fn payload_len_small_value() {
        assert_eq!(payload_len(100), 100);
    }

    #[test]
    fn payload_len_exact_u32_max() -> proptest::test_runner::TestCaseResult {
        let val = usize::try_from(u32::MAX)?;
        proptest::prop_assert_eq!(payload_len(val), u32::MAX);
        Ok(())
    }

    #[test]
    fn payload_len_over_u32_max_saturates() -> proptest::test_runner::TestCaseResult {
        let val = usize::try_from(u32::MAX)?
            .checked_add(1)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("usize too small"))?;
        proptest::prop_assert_eq!(
            payload_len(val),
            u32::MAX,
            "overflow should saturate to u32::MAX"
        );
        Ok(())
    }

    #[test]
    fn payload_len_large_value_saturates() {
        assert_eq!(payload_len(usize::MAX), u32::MAX);
    }

    #[test]
    fn answer_target_splits_step_and_slot_ranges() {
        assert_eq!(
            answer_target_from_ticket(7),
            Some(AnswerTarget::Step(StepIdx::new(7)))
        );
        assert_eq!(
            answer_target_from_ticket(65_536),
            Some(AnswerTarget::Slot(SlotIdx::new(0)))
        );
        assert_eq!(
            answer_target_from_ticket(131_071),
            Some(AnswerTarget::Slot(SlotIdx::new(u16::MAX)))
        );
        assert_eq!(answer_target_from_ticket(131_072), None);
        assert_eq!(answer_target_from_ticket(u64::MAX), None);
    }
}
