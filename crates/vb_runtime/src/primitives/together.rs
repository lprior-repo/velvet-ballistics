#![forbid(unsafe_code)]

use vb_core::errors::EngineError;
use vb_core::frame::RunFrame;
use vb_core::ids::{BranchCount, BranchIdx, SlotIdx, StepIdx};
use vb_core::value::SlotValue;
use vb_core::value_store::ValueStore;

use super::helpers::{
    expect_list, jump_to, preflight_slot_writes, require_next_step, require_output,
};

mod accumulator;
use accumulator::{append_to_accumulator, collect_join_result};

pub fn together_start(
    run: &mut RunFrame,
    store: &mut ValueStore,
    branches: &[StepIdx],
    _join: StepIdx,
    output: Option<SlotIdx>,
) -> Result<vb_core::EngineSignal, EngineError> {
    let (count, iter_output, first_branch) = validate_together_start(run, branches, output)?;
    let state = store.insert_list(Vec::<SlotValue>::new().into_boxed_slice())?;
    run.write_slot(iter_output, SlotValue::List(state))?;
    run.add_parallel_in_flight(count)?;
    jump_to(run, first_branch)
}

fn validate_together_start(
    run: &RunFrame,
    branches: &[StepIdx],
    output: Option<SlotIdx>,
) -> Result<(u16, SlotIdx, StepIdx), EngineError> {
    let count = validate_parallel_capacity(run, branches)?;
    let (iter_output, first_branch) = validate_together_targets(run, branches, output)?;
    Ok((count, iter_output, first_branch))
}

fn validate_parallel_capacity(run: &RunFrame, branches: &[StepIdx]) -> Result<u16, EngineError> {
    let count = u16::try_from(branches.len())
        .map_err(|_| EngineError::TogetherBranchLimitExceeded { max: u16::MAX })?;
    if count == 0 {
        return Err(EngineError::InvalidCompiledWorkflow {
            reason: "together_start requires at least one branch",
        });
    }
    run.parallel_with(count).map(|_lanes| count)
}

fn validate_together_targets(
    run: &RunFrame,
    branches: &[StepIdx],
    output: Option<SlotIdx>,
) -> Result<(SlotIdx, StepIdx), EngineError> {
    let iter_output = require_output(output, run.pc())?;
    if iter_output.get() >= run.slot_count() {
        return Err(EngineError::SlotOutOfBounds { slot: iter_output });
    }
    let first_branch =
        branches
            .first()
            .copied()
            .ok_or(EngineError::InternalInvariantViolation {
                reason: "together branches checked nonzero".into(),
            })?;
    if first_branch.get() >= run.step_count() {
        return Err(EngineError::InvalidProgramCounter { step: first_branch });
    }
    if run.executed() == u64::MAX {
        return Err(EngineError::StepCounterOverflow);
    }
    Ok((iter_output, first_branch))
}

pub fn together_branch(
    run: &mut RunFrame,
    store: &mut ValueStore,
    branch: impl Into<BranchIdx>,
    entry: StepIdx,
    _join: StepIdx,
    accumulator: SlotIdx,
    output: Option<SlotIdx>,
) -> Result<vb_core::EngineSignal, EngineError> {
    let branch = branch.into();
    if !branch.is_first() {
        let branch_output = require_output(output, run.pc())?;
        let previous_result = *run.read_slot(branch_output)?;
        expect_list(*run.read_slot(accumulator)?)?;
        preflight_slot_writes(run, &[accumulator], entry)?;
        append_to_accumulator(run, store, accumulator, previous_result, branch_output)?;
    }
    jump_to(run, entry)
}

pub fn together_join(
    run: &mut RunFrame,
    store: &mut ValueStore,
    branch_count: impl Into<BranchCount>,
    accumulator: SlotIdx,
    output: Option<SlotIdx>,
    next: Option<StepIdx>,
    step: StepIdx,
) -> Result<vb_core::EngineSignal, EngineError> {
    join_with_result(run, branch_count.into(), output, next, step, |run, out| {
        collect_join_result(run, store, accumulator, out)
    })
}

// The accumulator may allocate and mutate slots. Only invoke it after all
// control checks, and release lanes only after the output write succeeds.
pub(crate) fn join_with_result(
    run: &mut RunFrame,
    branch_count: BranchCount,
    output: Option<SlotIdx>,
    next: Option<StepIdx>,
    step: StepIdx,
    collect: impl FnOnce(&mut RunFrame, SlotIdx) -> Result<(SlotValue, vb_core::Taint), EngineError>,
) -> Result<vb_core::EngineSignal, EngineError> {
    let out = require_output(output, step)?;
    let target = require_next_step(run, next, step)?;
    let count = branch_count.get();
    if run.parallel_in_flight() < count {
        return Err(EngineError::InternalInvariantViolation {
            reason: "parallel_in_flight underflow".into(),
        });
    }
    preflight_slot_writes(run, &[out], target)?;
    let (final_list, combined_taint) = collect(run, out)?;
    run.write_slot_with_taint(out, final_list, combined_taint)?;
    run.sub_parallel_in_flight(count)?;
    jump_to(run, target)
}

#[cfg(test)]
#[path = "../together_tests/mod.rs"]
mod tests;

#[cfg(test)]
mod audit_tests {
    use super::*;

    #[test]
    fn together_branch_invalid_entry_does_not_mutate_accumulator()
    -> proptest::test_runner::TestCaseResult {
        let mut run = crate::test_harness::fresh_frame(4, 8)?;
        let mut store = ValueStore::new();
        let acc = SlotIdx::new(0);
        let out = SlotIdx::new(1);
        let initial_id = store
            .insert_list(Vec::<SlotValue>::new().into_boxed_slice())
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
        run.write_slot(acc, SlotValue::List(initial_id))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
        run.write_slot(out, SlotValue::I64(42))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;

        let oob_entry = StepIdx::new(99);
        let result = together_branch(
            &mut run,
            &mut store,
            BranchIdx::new(1),
            oob_entry,
            StepIdx::new(3),
            acc,
            Some(out),
        );
        proptest::prop_assert_eq!(
            result,
            Err(EngineError::InvalidProgramCounter { step: oob_entry })
        );
        let acc_after = *run
            .read_slot(acc)
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
        proptest::prop_assert_eq!(acc_after, SlotValue::List(initial_id));
        Ok(())
    }

    #[test]
    fn together_join_step_counter_overflow_preserves_state() -> proptest::test_runner::TestCaseResult
    {
        let mut base = crate::test_harness::fresh_frame(4, 8)?;
        let mut store = ValueStore::new();
        let acc = SlotIdx::new(0);
        let out = SlotIdx::new(1);
        let acc_id = store
            .insert_list(vec![SlotValue::I64(1)].into_boxed_slice())
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
        base.write_slot(acc, SlotValue::List(acc_id))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
        base.write_slot(out, SlotValue::I64(2))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
        base.add_parallel_in_flight(2)
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
        let mut cp = base.checkpoint_v1();
        cp.executed = u64::MAX;
        let mut run = RunFrame::from_checkpoint_v1(cp)
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;

        let result = together_join(
            &mut run,
            &mut store,
            BranchCount::new(2),
            acc,
            Some(out),
            Some(StepIdx::new(2)),
            StepIdx::ZERO,
        );
        proptest::prop_assert_eq!(result, Err(EngineError::StepCounterOverflow));
        proptest::prop_assert_eq!(run.parallel_in_flight(), 2);
        proptest::prop_assert_eq!(
            *run.read_slot(acc)
                .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?,
            SlotValue::List(acc_id)
        );
        proptest::prop_assert_eq!(
            *run.read_slot(out)
                .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?,
            SlotValue::I64(2)
        );
        Ok(())
    }
}
