#[test]
fn shard_remaining_capacity_decrements_on_enqueue() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 4,
        trace_capacity: 4,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.remaining_capacity(), 4);
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.remaining_capacity(), 3);
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.remaining_capacity(), 2);
    Ok(())
}

#[test]
fn shard_remaining_capacity_is_zero_when_full() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 2,
        trace_capacity: 4,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.remaining_capacity(), 0);
    Ok(())
}

#[test]
fn shard_is_queue_full_returns_false_initially() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.is_queue_full(), false);
    Ok(())
}

#[test]
fn shard_is_queue_full_returns_true_when_at_capacity() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 2,
        trace_capacity: 4,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.is_queue_full(), true);
    Ok(())
}

#[test]
fn shard_command_queue_capacity_returns_configured_value() -> proptest::test_runner::TestCaseResult
{
    let config = ShardConfig {
        command_queue_capacity: 512,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.command_queue_capacity(), 512);
    Ok(())
}

#[test]
fn shard_remaining_capacity_after_pop() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 4,
        trace_capacity: 4,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.remaining_capacity(), 2);
    proptest::prop_assert_eq!(shard.tick(), Ok(false));
    Ok(())
}

#[test]
fn shard_queue_len_decrements_after_tick() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 4,
        trace_capacity: 4,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel {
            run: super::RunId::new(999),
            reason: None
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.command_queue_len(), 1);
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    proptest::prop_assert_eq!(shard.command_queue_len(), 0);
    Ok(())
}

#[test]
fn shard_config_new_rejects_zero_command_queue_capacity() {
    let result = ShardConfig::new(0, 16, 4, 4, 1, vb_core::policy::RuntimePolicy::Relaxed);
    assert_eq!(
        result,
        Err(RuntimeError::CommandQueueCapacityExceeded {
            capacity: 0,
            max: MAX_COMMAND_QUEUE_CAPACITY
        })
    );
}

#[test]
fn shard_config_new_rejects_excessive_command_queue_capacity() {
    let result = ShardConfig::new(
        MAX_COMMAND_QUEUE_CAPACITY + 1,
        16,
        4,
        4,
        1,
        vb_core::policy::RuntimePolicy::Relaxed,
    );
    assert_eq!(
        result,
        Err(RuntimeError::CommandQueueCapacityExceeded {
            capacity: MAX_COMMAND_QUEUE_CAPACITY + 1,
            max: MAX_COMMAND_QUEUE_CAPACITY
        })
    );
}

#[test]
fn command_queue_capacity_predicate_matches_config_boundary() {
    assert_eq!(
        crate::shard::types::is_valid_command_queue_capacity(0),
        false
    );
    assert_eq!(
        crate::shard::types::is_valid_command_queue_capacity(1),
        true
    );
    assert_eq!(
        crate::shard::types::is_valid_command_queue_capacity(MAX_COMMAND_QUEUE_CAPACITY),
        true
    );
    assert_eq!(
        crate::shard::types::is_valid_command_queue_capacity(MAX_COMMAND_QUEUE_CAPACITY + 1),
        false
    );
}

#[test]
fn shard_config_new_rejects_zero_max_active_runs() {
    let result = ShardConfig::new(16, 16, 4, 0, 1, vb_core::policy::RuntimePolicy::Relaxed);
    assert_eq!(result, Err(RuntimeError::ActiveRunCapacityZero));
}

#[test]
fn shard_config_new_rejects_zero_trace_capacity() {
    let result = ShardConfig::new(16, 0, 4, 4, 1, vb_core::policy::RuntimePolicy::Relaxed);
    assert_eq!(
        result,
        Err(RuntimeError::UnsupportedOperation {
            operation: "trace_capacity_zero"
        })
    );
}

#[test]
fn shard_config_new_rejects_zero_step_budget_per_tick() {
    let result = ShardConfig::new(16, 16, 0, 4, 1, vb_core::policy::RuntimePolicy::Relaxed);
    assert_eq!(
        result,
        Err(RuntimeError::UnsupportedOperation {
            operation: "step_budget_per_tick_zero"
        })
    );
}

#[test]
fn shard_config_new_accepts_valid_parameters() {
    let result = ShardConfig::new(
        1024,
        4096,
        1000,
        512,
        256,
        vb_core::policy::RuntimePolicy::Relaxed,
    );
    assert_eq!(
        result,
        Ok(ShardConfig {
            command_queue_capacity: 1024,
            trace_capacity: 4096,
            step_budget_per_tick: 1000,
            max_active_runs: 512,
            max_open_gates: 256,
            policy: vb_core::policy::RuntimePolicy::Relaxed,
        })
    );
}

#[test]
fn runtime_error_command_queue_capacity_exceeded_has_diagnostic_code() {
    let error = RuntimeError::CommandQueueCapacityExceeded {
        capacity: 100000,
        max: MAX_COMMAND_QUEUE_CAPACITY,
    };
    assert_eq!(
        error.diagnostic_code(),
        RuntimeError::COMMAND_QUEUE_CAPACITY_EXCEEDED_CODE
    );
}

#[test]
fn runtime_error_active_run_capacity_zero_has_diagnostic_code() {
    let error = RuntimeError::ActiveRunCapacityZero;
    assert_eq!(
        error.diagnostic_code(),
        RuntimeError::ACTIVE_RUN_CAPACITY_ZERO_CODE
    );
}

fn do_with_retry_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_policy = vb_core::workflow::node(
        vb_core::ids::StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(1)),
        Some(vb_core::ids::StepIdx::new(1)),
    );
    let action = vb_core::workflow::node(
        vb_core::ids::StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(vb_core::ids::StepIdx::new(2)),
    );
    let retry_check = vb_core::workflow::node(
        vb_core::ids::StepIdx::new(2),
        CompiledNodeKind::RetryCheck {
            policy_slot: SlotIdx::new(1),
            body: vb_core::ids::StepIdx::new(1),
            exhausted: vb_core::ids::StepIdx::new(3),
        },
        None,
        None,
    );
    let finish = vb_core::workflow::node(
        vb_core::ids::StepIdx::new(3),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("do_with_retry"),
        digest: WorkflowDigest::from_bytes([6; 32]),
        nodes: Box::from([set_policy, action, retry_check, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([vb_core::value::ConstValue::I64(2)]),
        slot_count: 2,
        symbols_count: 0,
        entry: vb_core::ids::StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}
