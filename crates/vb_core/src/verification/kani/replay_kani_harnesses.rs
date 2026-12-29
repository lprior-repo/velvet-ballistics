#![forbid(unsafe_code)]
#[cfg(test)]
use super::ReplayAction;
use super::ReplayError;
use crate::frame::RunFrame;
#[cfg(test)]
use crate::ids::RunId;
use crate::ids::StepIdx;
use crate::value::SlotValue;
use crate::workflow::SlotBranch;
#[path = "replay_kani_shapes.rs"]
mod shapes;
use shapes::Shape;
#[cfg(kani)]
use shapes::materialize;
#[cfg(test)]
fn frame(shape: Shape, a: bool, b: bool) -> Result<RunFrame, crate::CoreError> {
    let mut run = RunFrame::new(
        RunId::new(0),
        StepIdx::ZERO,
        shape.node_count(),
        shape.slot_count(),
    )?;
    run.write_slot(shape.root(false), SlotValue::Bool(a))?;
    run.write_slot(shape.root(true), SlotValue::Bool(b))?;
    Ok(run)
}
#[cfg(test)]
fn outcome(result: Result<ReplayAction, ReplayError>) -> Result<StepIdx, ReplayError> {
    match result {
        Ok(ReplayAction::Continue(target)) => Ok(target),
        Err(error) => Err(error),
        _ => Err(ReplayError::Internal {
            reason: "unexpected action variant",
        }),
    }
}
#[cfg(test)]
fn replay_frame(
    shape: Shape,
    branches: &[SlotBranch],
    otherwise: Option<StepIdx>,
    a: bool,
    b: bool,
) -> Result<(Result<StepIdx, ReplayError>, RunFrame), Box<dyn std::error::Error>> {
    let mut run = frame(shape, a, b)?;
    let mut expected = run.clone();
    let expected_result = shape.expected(a, b);
    if let Ok(target) = expected_result {
        expected.set_pc(target)?;
        expected.increment_executed()?;
    }
    let result = outcome(super::choose::replay_choose_slot(
        &mut run, branches, otherwise,
    ));
    check_assert_eq!(run.executed(), u64::from(expected_result.is_ok()));
    check_assert_eq!(run, expected);
    Ok((result, run))
}
#[cfg(kani)]
use crate::replay::choose::ChoiceError;
#[cfg(kani)]
fn with_replay(
    shape: Shape,
    branches: &[SlotBranch],
    otherwise: Option<StepIdx>,
    a: bool,
    b: bool,
    mut check: impl FnMut(Result<StepIdx, ChoiceError>, StepIdx),
) {
    // The native bridge restores the full checkpoint for all 64 inputs.
    // Project its two live cells, optional leading hole and cursor here.
    use crate::value::{SlotCell, Taint};
    let cell = |value| SlotCell::value(SlotValue::Bool(value), Taint::Clean);
    let (first, second) = if shape.reverse_roots { (b, a) } else { (a, b) };
    let storage = [SlotCell::empty(), cell(first), cell(second)];
    let Some(cells) = storage.get(usize::from(!shape.shifted_roots)..) else {
        unreachable!("at most one leading hole")
    };
    assert_eq!(cells.len(), usize::from(shape.slot_count()));
    for (second, expected) in [(false, a), (true, b)] {
        assert!(
            matches!(cells.get(shape.root(second).as_usize()).and_then(SlotCell::value_ref), Some(SlotValue::Bool(value)) if *value == expected)
        );
    }
    let mut pc = StepIdx::ZERO;
    let mut executed = 0;
    let cursor = crate::frame::ReplayCursor {
        pc: &mut pc,
        executed: &mut executed,
        step_count: shape.node_count(),
    };
    let result = super::choose::choose_slot(cursor, cells, branches, otherwise);
    assert_eq!(executed, u64::from(result.is_ok()));
    if result.is_err() {
        assert_eq!(pc, StepIdx::ZERO);
    }
    check(result, pc);
}
#[cfg(kani)]
mod verification {
    use super::*;
    #[kani::proof]
    // Exact no-match reason: 46 bytes and the comparison exit.
    #[kani::unwind(47)]
    fn verify_replay_choose_slot_two_branches_no_panic() {
        let shape: Shape = kani::any();
        let a: bool = kani::any();
        let b: bool = kani::any();
        materialize(shape, |shape, branches, otherwise| {
            with_replay(shape, branches, otherwise, a, b, |result, pc| {
                assert_eq!(result, shape.expected_choice(a, b));
                match &result {
                    Ok(target) => assert_eq!(pc, *target),
                    Err(ChoiceError::Internal { reason }) => {
                        assert_eq!(*reason, "choose_slot no branch matched and no otherwise")
                    }
                    _ => assert_eq!(result, shape.expected_choice(a, b)),
                }
                kani::cover!(
                    shape.two_branches && result.is_ok(),
                    "two-branch replay reached"
                );
                kani::cover!(
                    !shape.two_branches && result.is_ok(),
                    "one-branch replay reached"
                );
                kani::cover!(
                    shape.otherwise && !a && !b && result.is_ok(),
                    "otherwise replay reached"
                );
                kani::cover!(
                    !shape.otherwise && !a && !b && result.is_err(),
                    "typed no-match error reached"
                );
            });
        });
    }
    #[kani::proof]
    // Exact no-match reason: 46 bytes and the comparison exit.
    #[kani::unwind(47)]
    fn verify_choose_slot_output_in_input_set() {
        let shape: Shape = kani::any();
        let a: bool = kani::any();
        let b: bool = kani::any();
        materialize(shape, |shape, branches, otherwise| {
            with_replay(shape, branches, otherwise, a, b, |result, pc| {
                assert_eq!(result, shape.expected_choice(a, b));
                match &result {
                    Ok(target) => {
                        let valid = *target == StepIdx::new(1)
                            || *target == StepIdx::new(2)
                            || *target == StepIdx::new(3);
                        assert!(valid);
                        assert!(
                            otherwise == Some(*target)
                                || branches.iter().any(|branch| branch.target == *target)
                        );
                        assert!(target.get() <= shape.branch_count() + 1);
                        assert_eq!(pc, *target);
                    }
                    Err(_) => assert_eq!(result, shape.expected_choice(a, b)),
                }
                kani::cover!(a, "first branch replay reached");
                kani::cover!(
                    !a && b && shape.two_branches,
                    "second branch replay reached"
                );
                kani::cover!(
                    shape.otherwise && !a && !b && result.is_ok(),
                    "fallback replay reached"
                );
                kani::cover!(
                    shape.shifted_roots && shape.reverse_roots,
                    "shifted reversed roots reached"
                );
            });
        });
    }
    #[kani::proof]
    // Exact no-match reason: 46 bytes and the comparison exit.
    #[kani::unwind(47)]
    fn verify_replay_deterministic_for_same_input() {
        let shape: Shape = kani::any();
        let a: bool = kani::any();
        let b: bool = kani::any();
        materialize(shape, |shape, branches, otherwise| {
            with_replay(shape, branches, otherwise, a, b, |result_a, pc_a| {
                with_replay(shape, branches, otherwise, a, b, |result_b, pc_b| {
                    assert_eq!(result_a, shape.expected_choice(a, b));
                    assert_eq!(result_a, result_b);
                    assert_eq!(pc_a, pc_b);
                    match (&result_a, &result_b) {
                        (Ok(a), Ok(b)) => assert_eq!(a, b),
                        _ => assert_eq!(result_a, shape.expected_choice(a, b)),
                    }
                    kani::cover!(
                        a && shape.two_branches,
                        "deterministic two-branch success reached"
                    );
                    kani::cover!(
                        shape.otherwise && !a && !b && !shape.two_branches && result_a.is_ok(),
                        "deterministic one-branch fallback reached"
                    );
                });
            });
        });
    }
}
#[cfg(test)]
#[path = "replay_kani_bridge_tests.rs"]
mod fixture_tests;

#[cfg(kani)]
#[path = "kani_choose_replay.rs"]
mod choose_cases;
