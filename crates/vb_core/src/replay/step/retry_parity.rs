use super::*;

fn retry_plan() -> Result<CompiledWorkflow, CoreError> {
    make_plan(
        vec![
            crate::workflow::node(
                StepIdx::new(0),
                CompiledNodeKind::RetryCheck {
                    policy_slot: SlotIdx::new(0),
                    body: StepIdx::new(1),
                    exhausted: StepIdx::new(2),
                },
                None,
                None,
            ),
            finish_node(1),
            finish_node(2),
        ],
        vec![],
    )
}
#[test]
fn replay_retry_keeps_taint_on_both_routes() -> proptest::test_runner::TestCaseResult {
    let plan = retry_plan()?;
    let slot = SlotIdx::new(0);
    for taint in [Taint::Clean, Taint::Secret, Taint::DerivedFromSecret] {
        for (attempt, target) in [(0, 1), (3, 2)] {
            let mut run = new_run(&plan)?;
            run.write_slot_with_taint(slot, SlotValue::I64(attempt), taint)?;
            replay_step(node_at(&plan, 0)?, &mut run, &mut ValueStore::new(), &plan)
                .map_err(replay_err_to_core)?;
            proptest::prop_assert_eq!(run.pc(), StepIdx::new(target));
            proptest::prop_assert_eq!(*run.read_slot(slot)?, SlotValue::I64(attempt + 1));
            proptest::prop_assert_eq!(run.read_taint(slot)?, taint);
        }
    }
    Ok(())
}

#[test]
fn replay_retry_trace_uses_shard_policy_not_resource_ceiling()
-> proptest::test_runner::TestCaseResult {
    let plan = retry_plan()?;
    let mut run = new_run(&plan)?;
    let slot = SlotIdx::new(0);
    run.write_slot(slot, SlotValue::I64(1))?;
    proptest::prop_assert_eq!(plan.resource_contract().max_retry_attempts, 3);
    crate::replay::step::replay_trace_step(
        node_at(&plan, 0)?,
        &mut run,
        &mut ValueStore::new(),
        &plan,
        &mut crate::replay::step::ReplayCollectStates::new(),
    )
    .map_err(replay_err_to_core)?;
    proptest::prop_assert_eq!(run.pc(), StepIdx::new(2));
    Ok(())
}

#[test]
fn replay_retry_explicit_limit_changes_same_attempt() -> proptest::test_runner::TestCaseResult {
    let plan = retry_plan()?;
    for (limit, target) in [(1, 2), (2, 1)] {
        let mut run = new_run(&plan)?;
        let slot = SlotIdx::new(0);
        run.write_slot_with_taint(slot, SlotValue::I64(1), Taint::Secret)?;
        let mut states = crate::replay::step::ReplayCollectStates::new().with_retry_limit(limit);
        crate::replay::step::replay_step_with_collect(
            node_at(&plan, 0)?,
            &mut run,
            &mut ValueStore::new(),
            &plan,
            &mut states,
        )
        .map_err(replay_err_to_core)?;
        proptest::prop_assert_eq!(run.pc(), StepIdx::new(target));
        proptest::prop_assert_eq!(run.read_taint(slot)?, Taint::Secret);
    }
    Ok(())
}

#[test]
fn replay_retry_boundary_inherits_run_limit() -> proptest::test_runner::TestCaseResult {
    let plan = retry_plan()?;
    let slot = SlotIdx::new(0);
    for (limit, target) in [(1, 2), (2, 1)] {
        let run = ReplayEngine::new(&plan)
            .with_retry_limit(limit)
            .replay_frame_at_boundary_with_inputs(
                StepIdx::new(target),
                &mut ValueStore::new(),
                &[(slot, SlotValue::I64(1), Taint::Secret)],
                |_| None,
            )
            .map_err(replay_err_to_core)?;
        proptest::prop_assert_eq!(run.pc(), StepIdx::new(target));
        proptest::prop_assert_eq!(run.read_taint(slot)?, Taint::Secret);
    }
    Ok(())
}

#[test]
fn replay_retry_rejects_bad_route_without_touching_secret() -> proptest::test_runner::TestCaseResult
{
    let plan = retry_plan()?;
    let slot = SlotIdx::new(0);
    for attempt in [0, 1] {
        let mut run = new_run(&plan)?;
        run.write_slot_with_taint(slot, SlotValue::I64(attempt), Taint::Secret)?;
        let before = run.checkpoint_v1();
        let bad = StepIdx::new(9);
        let result = super::super::control::replay_retry_check(&mut run, 1, slot, bad, bad);
        proptest::prop_assert!(result.is_err());
        proptest::prop_assert_eq!(run.checkpoint_v1(), before);
    }
    Ok(())
}
