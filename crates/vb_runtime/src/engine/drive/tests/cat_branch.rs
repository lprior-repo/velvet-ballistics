#![forbid(unsafe_code)]

use super::common::{dd, fin, mkr, mkwf, mkwfc, setc, tog};
use crate::engine::drive::compute_max_parallel_in_flight;
use crate::engine::types::{RuntimeEngineError, RuntimeSignal};
use vb_core::engine::StepBudget;
use vb_core::ids::{StepIdx, WorkflowDigest};
use vb_core::value::{ConstValue, SlotValue};
use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branch_limit_exceeded_fields_are_correct() -> proptest::test_runner::TestCaseResult {
        let max_val = usize::from(u16::MAX);
        let requested = usize::from(u16::MAX).saturating_add(1);
        let error = RuntimeEngineError::BranchLimitExceeded {
            max: max_val,
            requested,
        };
        match error {
            RuntimeEngineError::BranchLimitExceeded {
                max: got_max,
                requested: got_req,
            } => {
                proptest::prop_assert_eq!(got_max, max_val, "max should be u16::MAX as usize");
                proptest::prop_assert_eq!(got_req, requested, "requested should be u16::MAX + 1");
            }
            other => {
                let msg = format!("expected BranchLimitExceeded, got {other:?}");
                return Err(proptest::test_runner::TestCaseError::fail(msg));
            }
        }
        Ok(())
    }

    #[test]
    fn branch_limit_exceeded_display_message() {
        let max_val = usize::from(u16::MAX);
        let requested = usize::from(u16::MAX).saturating_add(1);
        let error = RuntimeEngineError::BranchLimitExceeded {
            max: max_val,
            requested,
        };
        let msg = format!("{error}");
        assert!(
            msg.contains(&max_val.to_string()),
            "display should contain max value: '{msg}'"
        );
        assert!(
            msg.contains(&requested.to_string()),
            "display should contain requested value: '{msg}'"
        );
    }

    #[test]
    fn branch_limit_exceeded_runtime_code_is_set() -> proptest::test_runner::TestCaseResult {
        let error = RuntimeEngineError::BranchLimitExceeded {
            max: usize::from(u16::MAX),
            requested: usize::from(u16::MAX).saturating_add(1),
        };
        match error.runtime_code() {
            Some(code) => proptest::prop_assert_eq!(
                code,
                RuntimeEngineError::BRANCH_LIMIT_EXCEEDED_RUNTIME_CODE,
                "BranchLimitExceeded should return its dedicated runtime code"
            ),
            None => {
                let msg = "BranchLimitExceeded should have a runtime code";
                return Err(proptest::test_runner::TestCaseError::fail(msg));
            }
        }
        Ok(())
    }

    #[test]
    fn compute_max_parallel_returns_branch_count_for_valid_workflow()
    -> proptest::test_runner::TestCaseResult {
        let wf = mkwf(
            vec![
                tog(0, 0, Box::from([1u16, 2]), 3),
                fin(1, 0),
                fin(2, 0),
                fin(3, 0),
            ],
            2,
            &[],
        )
        .map_err(proptest::test_runner::TestCaseError::fail)?;
        let result = compute_max_parallel_in_flight(&wf)
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e}")))?;
        proptest::prop_assert_eq!(
            result,
            2,
            "max parallel should equal the TogetherStart branch count"
        );
        Ok(())
    }

    #[test]
    fn compute_max_parallel_rejects_branch_count_exceeding_u16_max()
    -> proptest::test_runner::TestCaseResult {
        let branch_count = usize::from(u16::MAX).saturating_add(1);
        let branches: Box<[StepIdx]> = std::iter::repeat(StepIdx::new(0))
            .take(branch_count)
            .collect();

        let node = vb_core::workflow::node(
            StepIdx::new(0),
            CompiledNodeKind::TogetherStart {
                branches,
                join: StepIdx::new(0),
            },
            None,
            None,
        );

        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            name: "bh_branch_limit".into(),
            digest: WorkflowDigest::from_bytes([0; 32]),
            nodes: Box::from([node]),
            expressions: Box::from([]),
            accessors: Box::from([]),
            constants: Box::from([]),
            slot_count: 1,
            symbols_count: 0,
            entry: StepIdx::new(0),
            resource_contract: ResourceContract::DEFAULT,
            input_slots: Box::from([]),
            step_names: Box::from([Box::from("s0")]),
        };
        let wf = CompiledWorkflow::from_parts_unchecked(parts);

        let result = compute_max_parallel_in_flight(&wf);
        match result {
            Err(RuntimeEngineError::BranchLimitExceeded { max, requested }) => {
                proptest::prop_assert_eq!(
                    max,
                    usize::from(u16::MAX),
                    "max should be u16::MAX as usize"
                );
                proptest::prop_assert_eq!(
                    requested,
                    branch_count,
                    "requested should match the TogetherStart branch count"
                );
            }
            other => {
                let msg = format!("expected BranchLimitExceeded, got {other:?}");
                return Err(proptest::test_runner::TestCaseError::fail(msg));
            }
        }
        Ok(())
    }

    #[test]
    fn cat8_set_const_negative_propagates() -> proptest::test_runner::TestCaseResult {
        let wf = mkwfc(
            vec![setc(0, 0, 0, 1), fin(1, 0)],
            1,
            vec![ConstValue::I64(-10)],
            &[],
        )
        .map_err(proptest::test_runner::TestCaseError::fail)?;
        let mut r = mkr(2, 1).map_err(proptest::test_runner::TestCaseError::fail)?;
        let mut b = StepBudget::new(10);
        let sig = dd(&wf, &mut r, &mut b).map_err(proptest::test_runner::TestCaseError::fail)?;
        match sig {
            RuntimeSignal::Finished(v) => proptest::prop_assert_eq!(v, SlotValue::I64(-10)),
            other => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "expected Finished(I64(-10)), got {other:?}"
                )));
            }
        }
        Ok(())
    }
}
