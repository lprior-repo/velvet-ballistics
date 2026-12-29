use crate::{
    CompiledNodeKind, CompiledWorkflow, ConstIdx, ConstValue, ResourceContract, RunFrame, RunId,
    SlotIdx, SlotValue, StepIdx, Taint, ValueStore, WorkflowDigest, WorkflowParts,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn constant_plan() -> Result<CompiledWorkflow, crate::WorkflowError> {
    CompiledWorkflow::try_from_parts(WorkflowParts {
        name: "replay_compound_constants".into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: Box::from([
            crate::workflow::node(
                StepIdx::ZERO,
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(SlotIdx::ZERO),
                Some(StepIdx::new(1)),
            ),
            crate::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            ),
        ]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::from([ConstValue::I64(17)]),
        slot_count: 4,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::new([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::new([]),
    })
}

#[test]
fn together_join_keeps_null_list_and_item_taints() -> TestResult {
    for kind in 0..3 {
        let mut store = ValueStore::new();
        let mut run = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 4)?;
        run.set_max_parallel_in_flight(2);
        run.add_parallel_in_flight(2)?;
        let original = store
            .insert_list_with_taint(Box::from([SlotValue::I64(11)]), Box::from([Taint::Secret]))?;
        let last = match kind {
            0 => SlotValue::Null,
            1 => SlotValue::List(store.insert_list(Box::from([SlotValue::I64(23)]))?),
            _ => SlotValue::I64(29),
        };
        run.write_slot_with_taint(SlotIdx::ZERO, SlotValue::List(original), Taint::Secret)?;
        run.write_slot_with_taint(SlotIdx::new(1), last, Taint::TimeDependent)?;
        let node = crate::workflow::node(
            StepIdx::ZERO,
            CompiledNodeKind::TogetherJoin {
                branch_count: 2.into(),
                accumulator: SlotIdx::ZERO,
            },
            Some(SlotIdx::new(1)),
            Some(StepIdx::new(1)),
        );
        let action =
            super::together::replay_together_join(&mut run, &mut store, &node, 2, SlotIdx::ZERO)
                .map_err(|error| format!("replay join: {error:?}"))?;
        check_condition!(
            matches!(action, super::ReplayAction::Continue(step) if step == StepIdx::new(1))
        );
        let SlotValue::List(result) = *run.read_slot(SlotIdx::new(1))? else {
            return Err("Together result must be a list".into());
        };
        check_assert_eq!(store.list(result)?, &[SlotValue::I64(11), last]);
        check_assert_eq!(store.list_item_with_taint(result, 0)?.1, Taint::Secret);
        check_assert_eq!(
            store.list_item_with_taint(result, 1)?.1,
            Taint::TimeDependent
        );
        check_assert_eq!(store.list(original)?, &[SlotValue::I64(11)]);
        check_assert_eq!(run.parallel_in_flight(), 0);
        check_assert_eq!(run.executed(), 1);
    }
    Ok(())
}

#[test]
fn compound_starts_preserve_frame_and_store_at_counter_exhaustion() -> TestResult {
    let plan = constant_plan()?;
    for family in 0..3 {
        let mut store = ValueStore::new();
        let mut run = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 4)?;
        run.set_max_parallel_in_flight(2);
        let source = store.insert_list(Box::from([SlotValue::I64(7)]))?;
        run.write_slot_with_taint(SlotIdx::ZERO, SlotValue::List(source), Taint::Secret)?;
        run.write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(42), Taint::TimeDependent)?;
        let mut checkpoint = run.checkpoint_v1();
        checkpoint.executed = u64::MAX;
        let mut run = RunFrame::from_checkpoint_v1(checkpoint.clone())
            .map_err(|error| format!("frame restore: {error:?}"))?;
        let before_store = store.checkpoint_v1();
        let node = crate::workflow::node(
            StepIdx::ZERO,
            CompiledNodeKind::Nop,
            Some(SlotIdx::new(2)),
            Some(StepIdx::new(1)),
        );
        let result = match family {
            0 => super::for_each::replay_for_each_start(
                &mut run,
                &mut store,
                &node,
                SlotIdx::ZERO,
                SlotIdx::new(1),
                1,
                StepIdx::new(1),
                StepIdx::new(1),
            ),
            1 => super::reduce::replay_reduce_start(
                &plan,
                &mut run,
                &mut store,
                &node,
                SlotIdx::ZERO,
                SlotIdx::new(1),
                ConstIdx::new(0),
                1,
                StepIdx::new(1),
                StepIdx::new(1),
            ),
            _ => super::together::replay_together_start(
                &mut run,
                &mut store,
                &node,
                &[StepIdx::new(1)],
            ),
        };
        check_condition!(result.is_err());
        check_assert_eq!(run.checkpoint_v1(), checkpoint, "family {family}");
        check_assert_eq!(store.checkpoint_v1(), before_store, "family {family}");
    }
    Ok(())
}

#[test]
fn reduce_rejects_oversized_source_before_accumulator_write() -> TestResult {
    let plan = constant_plan()?;
    let mut store = ValueStore::new();
    let mut run = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 4)?;
    let source = store.insert_list(Box::from([SlotValue::I64(7)]))?;
    run.write_slot(SlotIdx::ZERO, SlotValue::List(source))?;
    run.write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(42), Taint::Secret)?;
    let before = run.checkpoint_v1();
    let before_store = store.checkpoint_v1();
    let node = crate::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Nop,
        Some(SlotIdx::new(2)),
        Some(StepIdx::new(1)),
    );
    let result = super::reduce::replay_reduce_start(
        &plan,
        &mut run,
        &mut store,
        &node,
        SlotIdx::ZERO,
        SlotIdx::new(1),
        ConstIdx::new(0),
        0,
        StepIdx::new(1),
        StepIdx::new(1),
    );
    check_condition!(matches!(
        result,
        Err(crate::replay::ReplayError::Internal {
            reason: "reduce item count exceeds limit during replay"
        })
    ));
    check_assert_eq!(run.checkpoint_v1(), before);
    check_assert_eq!(store.checkpoint_v1(), before_store);
    Ok(())
}

#[test]
fn together_branch_and_join_preserve_state_on_preflight_failure() -> TestResult {
    let mut store = ValueStore::new();
    let acc = store.insert_list(Box::from([SlotValue::I64(1)]))?;
    let mut run = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 4)?;
    run.set_max_parallel_in_flight(2);
    run.add_parallel_in_flight(2)?;
    run.write_slot(SlotIdx::ZERO, SlotValue::List(acc))?;
    run.write_slot(SlotIdx::new(1), SlotValue::I64(2))?;
    let before = run.checkpoint_v1();
    let before_store = store.checkpoint_v1();

    let bad_branch = crate::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::TogetherBranch {
            branch: 1.into(),
            entry: StepIdx::new(9),
            accumulator: SlotIdx::ZERO,
            join: StepIdx::new(1),
        },
        Some(SlotIdx::new(1)),
        None,
    );
    let branch_err = super::together::replay_together_branch(
        &mut run,
        &mut store,
        &bad_branch,
        1,
        StepIdx::new(9),
        SlotIdx::ZERO,
    );
    if branch_err.is_ok() || run.checkpoint_v1() != before || store.checkpoint_v1() != before_store
    {
        return Err("TogetherBranch mutated state on out-of-bounds entry".into());
    }

    let bad_join = crate::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::TogetherJoin {
            branch_count: 2.into(),
            accumulator: SlotIdx::ZERO,
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(9)),
    );
    let join_err =
        super::together::replay_together_join(&mut run, &mut store, &bad_join, 2, SlotIdx::ZERO);
    if join_err.is_ok() || run.checkpoint_v1() != before || store.checkpoint_v1() != before_store {
        return Err("TogetherJoin mutated state on out-of-bounds continuation".into());
    }
    Ok(())
}

#[test]
fn repeat_and_retry_preserve_state_on_preflight_failure() -> TestResult {
    let plan = constant_plan()?;
    let mut run = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 4)?;
    let packed = i64::from(3_u16)
        .checked_shl(32)
        .ok_or("repeat shift overflow")?;
    run.write_slot(SlotIdx::ZERO, SlotValue::I64(packed))?;
    run.write_slot(SlotIdx::new(1), SlotValue::I64(0))?;
    let before = run.checkpoint_v1();

    let bad_repeat_check = crate::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::RepeatCheck {
            attempt_slot: SlotIdx::ZERO,
            done: StepIdx::new(1),
        },
        None,
        None,
    );
    let check_err = super::repeat::replay_repeat_check(
        &mut run,
        &bad_repeat_check,
        SlotIdx::ZERO,
        StepIdx::new(1),
    );
    if check_err.is_ok() || run.checkpoint_v1() != before {
        return Err("RepeatCheck mutated attempt_slot when next step was missing".into());
    }

    let retry_err = super::control::replay_retry_check(
        &mut run,
        plan.resource_contract().max_retry_attempts,
        SlotIdx::new(1),
        StepIdx::new(9),
        StepIdx::new(1),
    );
    if retry_err.is_ok() || run.checkpoint_v1() != before {
        return Err("RetryCheck mutated policy_slot on out-of-bounds body target".into());
    }
    Ok(())
}
