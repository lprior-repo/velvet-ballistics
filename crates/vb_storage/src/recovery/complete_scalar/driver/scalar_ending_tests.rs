use super::{Driver, ReplayAction, TraceReplayInput, TraceReplayMode, replay_driver};
use crate::recovery::tests::deterministic_plan;
use crate::recovery::types::RecoveryError;
use crate::test_assertions::TestResult;
use TraceReplayMode::{OwnedArena, Scalar};
use vb_core::replay::SuspensionKind;
use vb_core::{CompiledWorkflow, RunId};

fn driver(plan: &CompiledWorkflow) -> TestResult<Driver<'_>> {
    let input = TraceReplayInput {
        initial_inputs: &[],
        store_checkpoint: None,
        rewind_points: &[],
        mode: Scalar,
    };
    Ok(replay_driver(plan, &input, &[], RunId::new(917))?)
}
fn refuses(driver: &Driver<'_>, mode: TraceReplayMode, reason: &str) {
    assert!(matches!(driver.validate_final_state(mode),
        Err(RecoveryError::ReplayDivergence { step, detail })
        if step == driver.frame.pc() && detail == reason));
}

#[test]
fn final_refusals_keep_first_error_and_allow_owned_reservations() -> TestResult {
    let plan = deterministic_plan()?;
    let mut d = driver(&plan)?;
    d.budgeted_admission = true;
    d.active = Some((plan.entry(), ReplayAction::Finished));
    d.frame.set_max_parallel_in_flight(u16::MAX);
    d.frame.add_parallel_in_flight(u16::MAX)?;
    d.finished = true;
    refuses(&d, Scalar, "budget origin missing");
    d.origin_seen = true;
    refuses(&d, Scalar, "incomplete step receipt");
    d.active = None;
    refuses(&d, Scalar, "unknown scalar parallel reservations");
    refuses(&d, OwnedArena, "terminal receipt missing");
    d.terminal = true;
    d.validate_final_state(OwnedArena)?;
    d.frame.sub_parallel_in_flight(u16::MAX)?;
    d.validate_final_state(Scalar)?;
    Ok(())
}

#[test]
fn active_wait_requires_its_pending_boundary() -> TestResult {
    let plan = deterministic_plan()?;
    let mut d = driver(&plan)?;
    let step = plan.entry();
    d.active = Some((
        step,
        ReplayAction::Suspended {
            step,
            kind: SuspensionKind::WaitUntil,
        },
    ));
    refuses(&d, Scalar, "incomplete step receipt");
    d.waiting = Some((step, 1));
    d.validate_final_state(Scalar)?;
    Ok(())
}
