#![forbid(unsafe_code)]

use super::common::{fin, mkr, mkwf, mkwfc, nop, setc, ws};
use crate::engine::drive::drive_with_actions;
use crate::engine::types::{RetryPolicy, RuntimeSignal};
use vb_core::engine::StepBudget;
use vb_core::value::{ConstValue, SlotValue};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dwa_empty_contracts_returns_finished() -> proptest::test_runner::TestCaseResult {
        let wf =
            mkwf(vec![fin(0, 0)], 2, &[0]).map_err(proptest::test_runner::TestCaseError::fail)?;
        let mut r = mkr(1, 2).map_err(proptest::test_runner::TestCaseError::fail)?;
        ws(&mut r, 0, SlotValue::I64(7)).map_err(proptest::test_runner::TestCaseError::fail)?;
        let mut b = StepBudget::new(10);
        let sig = drive_with_actions(&wf, &mut r, &mut b, &[], RetryPolicy::NEVER)
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e}")))?;
        match sig {
            RuntimeSignal::Finished(v) => proptest::prop_assert_eq!(v, SlotValue::I64(7)),
            other => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "expected Finished(I64(7)), got {other:?}"
                )));
            }
        }
        Ok(())
    }

    #[test]
    fn dwa_single_nop_budget_one() -> Result<(), String> {
        let wf = mkwf(vec![nop(0, 1), fin(1, 0)], 2, &[0])?;
        let mut r = mkr(2, 2)?;
        ws(&mut r, 0, SlotValue::I64(0))?;
        let mut b = StepBudget::new(1);
        let sig = drive_with_actions(&wf, &mut r, &mut b, &[], RetryPolicy::NEVER)
            .map_err(|e| format!("{e}"))?;
        match sig {
            RuntimeSignal::StepBudgetExhausted => Ok(()),
            other => Err(format!("expected StepBudgetExhausted, got {other:?}")),
        }
    }

    #[test]
    fn dwa_budget_exhaustion() -> proptest::test_runner::TestCaseResult {
        let wf = mkwf(vec![nop(0, 1), nop(1, 2), fin(2, 0)], 2, &[0])
            .map_err(proptest::test_runner::TestCaseError::fail)?;
        let mut r = mkr(3, 2).map_err(proptest::test_runner::TestCaseError::fail)?;
        ws(&mut r, 0, SlotValue::I64(0)).map_err(proptest::test_runner::TestCaseError::fail)?;
        let mut b = StepBudget::new(1);
        let sig = drive_with_actions(&wf, &mut r, &mut b, &[], RetryPolicy::NEVER)
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e}")))?;
        proptest::prop_assert_eq!(sig, RuntimeSignal::StepBudgetExhausted);
        Ok(())
    }

    #[test]
    fn dwa_set_const_step() -> proptest::test_runner::TestCaseResult {
        let wf = mkwfc(
            vec![setc(0, 0, 0, 1), fin(1, 0)],
            2,
            vec![ConstValue::I64(42)],
            &[],
        )
        .map_err(proptest::test_runner::TestCaseError::fail)?;
        let mut r = mkr(2, 2).map_err(proptest::test_runner::TestCaseError::fail)?;
        let mut b = StepBudget::new(10);
        let sig = drive_with_actions(&wf, &mut r, &mut b, &[], RetryPolicy::NEVER)
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e}")))?;
        match sig {
            RuntimeSignal::Finished(v) => proptest::prop_assert_eq!(v, SlotValue::I64(42)),
            other => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "expected Finished(I64(42)), got {other:?}"
                )));
            }
        }
        Ok(())
    }
}
