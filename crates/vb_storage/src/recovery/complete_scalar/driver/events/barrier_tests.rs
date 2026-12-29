use super::super::{TraceReplayInput, TraceReplayMode, replay_driver};
use super::{Driver, E, RecoveryError};
use crate::recovery::tests::deterministic_plan;
use crate::test_assertions::TestResult;
use crate::{EventSeq, RunInputBinding, RunPolicyPin};
use vb_core::{AggregateResourceBudget, CapabilitySet, CompiledWorkflow, RunId, RuntimePolicy};

fn driver(plan: &CompiledWorkflow, run: RunId) -> TestResult<Driver<'_>> {
    let input = TraceReplayInput {
        initial_inputs: &[],
        store_checkpoint: None,
        rewind_points: &[],
        mode: TraceReplayMode::Scalar,
    };
    Ok(replay_driver(plan, &input, &[], run)?)
}

fn accepted(plan: &CompiledWorkflow, run: RunId) -> E {
    E::RunAccepted {
        run,
        seq: EventSeq::ZERO,
        workflow: plan.digest(),
    }
}

fn admission(plan: &CompiledWorkflow, run: RunId) -> TestResult<E> {
    Ok(E::RunAdmissionBudget {
        run,
        seq: EventSeq::new(1),
        artifact_digest: plan.digest(),
        input_digest: RunInputBinding::Digest(plan.digest()),
        policy_pin: RunPolicyPin::Pinned(plan.digest()),
        granted_capabilities: CapabilitySet::empty(),
        policy: RuntimePolicy::Strict,
        budget: AggregateResourceBudget::from_workflow(plan)?,
    })
}

#[test]
fn execution_closes_the_prefix_and_late_origin_cannot_reopen_it() -> TestResult {
    let plan = deterministic_plan()?;
    let run = RunId::new(814);
    let mut replay = driver(&plan, run)?;
    replay.apply_bound_event(&accepted(&plan, run))?;
    replay.apply_bound_event(&admission(&plan, run)?)?;
    check_condition!(!replay.admission_prefix_closed);
    let origin = |n| E::RunBudgetOriginEvent {
        run,
        seq: EventSeq::new(n),
        started_millis: 7,
    };
    let mut control = replay.clone();
    control.apply_bound_event(&origin(2))?;
    check_condition!(control.origin_seen && !control.admission_prefix_closed);
    replay.apply_bound_event(&E::StepStarted {
        run,
        seq: EventSeq::new(2),
        step: plan.entry(),
        attempt: 1,
    })?;
    check_condition!(replay.admission_prefix_closed);
    check_condition!(matches!(replay.apply_bound_event(&origin(3)),
        Err(RecoveryError::ReplayDivergence { detail, .. }) if detail.starts_with("unsupported or out-of-order bound event")));
    check_condition!(replay.admission_prefix_closed && !replay.origin_seen);
    Ok(())
}

#[test]
fn invalid_sequence_stops_before_prefix_or_position_changes() -> TestResult {
    let plan = deterministic_plan()?;
    let run = RunId::new(815);
    let mut replay = driver(&plan, run)?;
    replay.apply_bound_event(&accepted(&plan, run))?;
    for (owner, n) in [(RunId::new(816), 1), (run, 0), (run, 2)] {
        let row = E::StepStarted {
            run: owner,
            seq: EventSeq::new(n),
            step: plan.entry(),
            attempt: 1,
        };
        check_condition!(matches!(replay.apply_bound_event(&row),
            Err(RecoveryError::ReplayDivergence { step, detail })
                if step == plan.entry() && detail == "incomplete bound event sequence"));
        check_assert_eq!(replay.previous_seq, Some(0));
        check_condition!(!replay.admission_prefix_closed && !replay.started);
    }
    replay.apply_bound_event(&admission(&plan, run)?)?;
    check_assert_eq!(replay.previous_seq, Some(1));
    Ok(())
}

#[test]
fn sequence_barrier_allows_nonzero_first_but_never_wraps() -> TestResult {
    let plan = deterministic_plan()?;
    let run = RunId::new(817);
    let mut replay = driver(&plan, run)?;
    let row = |seq| E::RunBudgetOriginEvent {
        run,
        seq,
        started_millis: 7,
    };
    replay.validate_sequence(&row(EventSeq::new(u64::MAX - 1)))?;
    replay.validate_sequence(&row(EventSeq::MAX))?;
    check_condition!(matches!(replay.validate_sequence(&row(EventSeq::ZERO)),
        Err(RecoveryError::ReplayDivergence { detail, .. }) if detail == "incomplete bound event sequence"));
    check_assert_eq!(replay.previous_seq, Some(u64::MAX));
    Ok(())
}

#[path = "scalar_replay.rs"]
mod scalar_replay;

#[path = "rewind_replay.rs"]
mod rewind_replay;
