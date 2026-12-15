use vb_core::capability::CapabilitySet;
use vb_core::ids::{ConstIdx, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::value::ConstValue;
use vb_core::workflow::{CompiledNodeKind, ResourceContract, WorkflowParts};

use crate::RuntimeError;

use super::{MAX_COMMAND_QUEUE_CAPACITY, Shard, ShardCommand, ShardConfig, ShardHealth};

fn finished_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_const = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(1)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("finished"),
        digest: WorkflowDigest::from_bytes([2; 32]),
        nodes: Box::from([set_const, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::Bool(true)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn small_config() -> ShardConfig {
    ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    }
}

#[test]
fn config_new_accepts_min_valid_capacity() {
    let result = ShardConfig::new(1, 1, 1, 1, 1, vb_core::policy::RuntimePolicy::Relaxed);
    let expected = ShardConfig {
        command_queue_capacity: 1,
        trace_capacity: 1,
        step_budget_per_tick: 1,
        max_active_runs: 1,
        max_open_gates: 1,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    assert_eq!(result, Ok(expected));
}

#[test]
fn config_new_rejects_zero_capacity() {
    let result = ShardConfig::new(0, 1, 1, 1, 1, vb_core::policy::RuntimePolicy::Relaxed);
    assert_eq!(
        result,
        Err(RuntimeError::CommandQueueCapacityExceeded {
            capacity: 0,
            max: MAX_COMMAND_QUEUE_CAPACITY,
        })
    );
}

#[test]
fn config_new_rejects_capacity_exceeding_max() {
    let too_large = MAX_COMMAND_QUEUE_CAPACITY.saturating_add(1);
    let result = ShardConfig::new(
        too_large,
        1,
        1,
        1,
        1,
        vb_core::policy::RuntimePolicy::Relaxed,
    );
    assert_eq!(
        result,
        Err(RuntimeError::CommandQueueCapacityExceeded {
            capacity: too_large,
            max: MAX_COMMAND_QUEUE_CAPACITY,
        })
    );
}

#[test]
fn config_new_rejects_zero_max_active_runs() {
    let result = ShardConfig::new(1, 1, 1, 0, 1, vb_core::policy::RuntimePolicy::Relaxed);
    assert_eq!(result, Err(RuntimeError::ActiveRunCapacityZero));
}

#[test]
fn config_new_rejects_zero_max_open_gates() {
    let result = ShardConfig::new(1, 1, 1, 1, 0, vb_core::policy::RuntimePolicy::Relaxed);
    assert_eq!(result, Err(RuntimeError::OpenGateCapacityZero));
}

#[test]
fn config_default_open_gate_capacity_is_1024() {
    assert_eq!(ShardConfig::default().max_open_gates, 1024);
    assert_eq!(ShardConfig::default().max_active_runs, 1024);
}

#[test]
fn config_new_accepts_max_command_queue_capacity() {
    let result = ShardConfig::new(
        MAX_COMMAND_QUEUE_CAPACITY,
        1,
        1,
        1,
        1,
        vb_core::policy::RuntimePolicy::Relaxed,
    );
    let expected = ShardConfig {
        command_queue_capacity: MAX_COMMAND_QUEUE_CAPACITY,
        trace_capacity: 1,
        step_budget_per_tick: 1,
        max_active_runs: 1,
        max_open_gates: 1,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    assert_eq!(result, Ok(expected));
}

#[test]
fn config_new_preserves_all_fields() {
    let config = ShardConfig::new(
        64,
        128,
        256,
        32,
        16,
        vb_core::policy::RuntimePolicy::Relaxed,
    );
    assert_eq!(
        config,
        Ok(ShardConfig {
            command_queue_capacity: 64,
            trace_capacity: 128,
            step_budget_per_tick: 256,
            max_active_runs: 32,
            max_open_gates: 16,
            policy: vb_core::policy::RuntimePolicy::Relaxed,
        })
    );
}

#[test]
fn shard_new_creates_empty_shard() -> proptest::test_runner::TestCaseResult {
    let shard = Shard::new(small_config())?;
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.command_queue_len(), 0);
    proptest::prop_assert_eq!(shard.is_shutting_down(), false);
    Ok(())
}

#[test]
fn enqueue_and_capacity_tracking() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 4,
        trace_capacity: 4,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.command_queue_capacity(), 4);
    proptest::prop_assert_eq!(shard.remaining_capacity(), 4);
    proptest::prop_assert_eq!(shard.is_queue_full(), false);
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.command_queue_len(), 1);
    proptest::prop_assert_eq!(shard.remaining_capacity(), 3);
    Ok(())
}

#[test]
fn queue_full_at_capacity_boundary() -> proptest::test_runner::TestCaseResult {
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
    proptest::prop_assert_eq!(shard.remaining_capacity(), 0);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Shutdown),
        Err(RuntimeError::QueueFull)
    );
    Ok(())
}

#[test]
fn tick_on_empty_queue_returns_true() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    Ok(())
}

#[test]
fn tick_processes_shutdown_returns_false() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(false));
    proptest::prop_assert_eq!(shard.is_shutting_down(), true);
    Ok(())
}

#[test]
fn tick_after_shutdown_always_returns_false() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(false));
    proptest::prop_assert_eq!(shard.tick(), Ok(false));
    Ok(())
}

#[test]
fn drain_for_shutdown_processes_pending_commands() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 4,
        trace_capacity: 4,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let mut shard = Shard::new(config)?;
    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run: RunId::new(1),
            workflow: wf,
            caps: CapabilitySet::empty(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.drain_for_shutdown(), Ok(()));
    proptest::prop_assert_eq!(shard.is_shutting_down(), true);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    Ok(())
}

#[test]
fn drain_for_shutdown_on_empty_queue_hits_capacity_limit() -> proptest::test_runner::TestCaseResult
{
    let config = ShardConfig {
        command_queue_capacity: 2,
        trace_capacity: 4,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(
        shard.drain_for_shutdown(),
        Err(RuntimeError::ShutdownInProgress)
    );
    Ok(())
}
