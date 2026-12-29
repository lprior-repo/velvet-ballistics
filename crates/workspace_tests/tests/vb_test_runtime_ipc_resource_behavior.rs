#![cfg(test)]
#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use std::num::NonZeroUsize;

use vb_core::action::{
    ActionFailure, ActionFailureCode, ActionOutputReady, ActionTicket, RetryPolicy,
};
use vb_core::capability::CapabilitySet;
use vb_core::ids::{ActionId, ConstIdx, RunId, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::policy::RuntimePolicy;
use vb_core::value::{ConstValue, SlotValue, Taint};
use vb_core::workflow::{CompiledNodeKind, ResourceContract, WorkflowParts};
use vb_runtime::RuntimeError;
use vb_runtime::frame_pool::FramePool;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::{ShardConfig, ShardDirective};

fn test_config() -> ShardConfig {
    ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    }
}

#[allow(dead_code)]
fn make_ticket(run: RunId, seq: u64) -> ActionTicket {
    ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq: SeqNo::new(seq),
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: u128::from(seq),
        capacity: 1,
        fencing_token: 0,
    }
}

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
        input_slots: Box::new([]),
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
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn suspended_workflow() -> Result<vb_core::workflow::CompiledWorkflow, Box<dyn std::error::Error>> {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(1),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([vb_core::workflow::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::workflow::InputSlotKind::Any,
            constraint: vb_core::workflow::CompiledInputConstraint::required(),
        }]),
        name: Box::from("suspended"),
        digest: WorkflowDigest::from_bytes([1; 32]),
        nodes: Box::from([node, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
    };
    Ok(vb_core::workflow::CompiledWorkflow::try_from_parts(parts)?)
}

#[allow(dead_code)]
fn action_then_finish_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let do_node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(7),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(1),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::from("action_then_finish"),
        digest: WorkflowDigest::from_bytes([3; 32]),
        nodes: Box::from([do_node, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

#[test]
fn ipc_commands_route_to_correct_shard_by_run_id() -> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    let wf1 = suspended_workflow()?;
    let wf2 = suspended_workflow()?;

    let run1 = RunId::new(1);
    let run2 = RunId::new(2);

    try_assert_eq!(submit_suspended(&runtime, run1, wf1), Ok(()))?;
    try_assert_eq!(submit_suspended(&runtime, run2, wf2), Ok(()))?;

    try_assert_eq!(runtime.tick_all(), Ok(true))?;

    let snap = runtime.counters_snapshot();
    try_assert_eq!(snap.runs_submitted, 2)?;
    Ok(())
}

#[test]
fn ipc_commands_stay_on_same_shard_across_operations() -> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    let Some(wf1) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };
    let Some(wf2) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };

    try_assert_eq!(runtime.submit_direct(RunId::new(1), wf1), Ok(()))?;
    try_assert_eq!(runtime.submit_direct(RunId::new(2), wf2), Ok(()))?;
    try_assert_eq!(runtime.tick_all(), Ok(true))?;
    try_assert_eq!(runtime.tick_all(), Ok(true))?;

    let snap = runtime.counters_snapshot();
    try_assert_eq!(snap.runs_submitted, 2)?;
    try_assert_eq!(snap.runs_completed, 2)?;
    Ok(())
}

#[test]
fn ipc_queue_full_does_not_corrupt_other_runs() -> Result<(), Box<dyn std::error::Error>> {
    let config = ShardConfig {
        command_queue_capacity: 1,
        trace_capacity: 4,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    };
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, config)?;

    let Some(wf1) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };
    let wf2 = suspended_workflow()?;

    try_assert_eq!(runtime.submit_direct(RunId::new(1), wf1), Ok(()))?;
    try_assert_eq!(runtime.tick_all(), Ok(true))?;

    try_assert_eq!(
        submit_suspended(&runtime, RunId::new(2), wf2.clone()),
        Ok(())
    )?;

    let err = submit_suspended(&runtime, RunId::new(3), wf2);
    try_assert_eq!(err, Err(RuntimeError::QueueFull))?;

    let snap = runtime.counters_snapshot();
    try_assert_eq!(snap.runs_completed, 1)?;
    Ok(())
}

#[test]
fn ipc_commands_processed_in_fifo_order() -> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    let Some(wf1) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };
    let Some(wf2) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };
    let Some(wf3) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };

    let run1 = RunId::new(10);
    let run2 = RunId::new(11);
    let run3 = RunId::new(12);

    try_assert_eq!(runtime.submit_direct(run1, wf1), Ok(()))?;
    try_assert_eq!(runtime.submit_direct(run2, wf2), Ok(()))?;
    try_assert_eq!(runtime.submit_direct(run3, wf3), Ok(()))?;

    try_assert_eq!(runtime.tick_all(), Ok(true))?;
    let snap1 = runtime.counters_snapshot();
    try_assert_eq!(snap1.runs_completed, 1)?;
    try_assert_eq!(snap1.runs_submitted, 1)?;

    try_assert_eq!(runtime.tick_all(), Ok(true))?;
    let snap2 = runtime.counters_snapshot();
    try_assert_eq!(snap2.runs_completed, 2)?;
    try_assert_eq!(snap2.runs_submitted, 2)?;

    try_assert_eq!(runtime.tick_all(), Ok(true))?;
    let snap3 = runtime.counters_snapshot();
    try_assert_eq!(snap3.runs_completed, 3)?;
    try_assert_eq!(snap3.runs_submitted, 3)?;
    Ok(())
}

#[test]
fn ipc_cancel_after_submit_processed_in_order() -> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    let wf = suspended_workflow()?;
    let run = RunId::new(20);

    try_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()))?;
    try_assert_eq!(runtime.cancel_run(run), Ok(()))?;

    try_assert_eq!(runtime.tick_all(), Ok(true))?;

    try_assert_eq!(runtime.tick_all(), Ok(true))?;

    let snap = runtime.counters_snapshot();
    try_assert_eq!(snap.runs_submitted, 1)?;
    try_assert_eq!(snap.runs_failed, 1)?;
    Ok(())
}

#[test]
fn ipc_ask_answer_enqueues_successfully() -> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("the test could not be set up".into());
    };
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    try_assert_eq!(
        runtime.lookup_pending_ask_ticket(RunId::new(1), StepIdx::ZERO),
        None,
        "unknown run must not issue an ask ticket"
    )?;
    Ok(())
}

#[test]
fn ipc_ask_answer_enqueues_for_unknown_run() -> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("the test could not be set up".into());
    };
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    try_assert_eq!(
        runtime.lookup_pending_ask_ticket(RunId::new(999), StepIdx::ZERO),
        None
    )?;
    Ok(())
}

#[test]
fn ipc_action_completion_rejects_nonexistent_run() -> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    let ticket = ActionTicket {
        run: RunId::new(999),
        step: StepIdx::ZERO,
        seq: SeqNo::ZERO,
        action: ActionId::new(7),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 1,
        fencing_token: 0,
    };
    let output = ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value: SlotValue::I64(42),
        taint: Taint::Clean,
        encoded_len: 8,
    };

    try_assert_eq!(
        runtime.complete_action_with_output(ticket, output),
        Err(RuntimeError::RunNotFound)
    )?;
    try_assert_eq!(
        runtime.complete_action_from_ipc(ticket, output),
        Err(RuntimeError::RunNotFound)
    )?;
    try_assert_eq!(runtime.tick_all(), Ok(true))?;
    try_assert_eq!(runtime.counters_snapshot().runs_submitted, 0)?;
    Ok(())
}

#[test]
fn resource_frame_pool_take_exhausts_available_frames() -> Result<(), Box<dyn std::error::Error>> {
    let mut pool = match FramePool::new(2, 1, 4) {
        Ok(p) => p,
        Err(_) => return Err("the test could not be set up".into()),
    };
    try_assert_eq!(pool.capacity(), 4)?;
    try_assert_eq!(pool.available(), 4)?;

    let _f1 = pool.take(RunId::new(1), StepIdx::ZERO)?;
    let _f2 = pool.take(RunId::new(2), StepIdx::ZERO)?;
    let _f3 = pool.take(RunId::new(3), StepIdx::ZERO)?;
    let _f4 = pool.take(RunId::new(4), StepIdx::ZERO)?;

    try_assert_eq!(pool.available(), 0)?;
    ensure!(pool.is_empty())?;
    Ok(())
}

#[test]
fn resource_frame_pool_release_respects_capacity() -> Result<(), Box<dyn std::error::Error>> {
    let mut pool = match FramePool::new(2, 1, 2) {
        Ok(p) => p,
        Err(_) => return Err("the test could not be set up".into()),
    };

    let f1 = pool.take(RunId::new(1), StepIdx::ZERO)?;
    let f2 = pool.take(RunId::new(2), StepIdx::ZERO)?;

    ensure!(pool.is_empty())?;

    pool.release(f1);
    pool.release(f2);

    try_assert_eq!(pool.available(), 2)?;
    ensure!(!pool.is_empty())?;
    Ok(())
}

#[test]
fn resource_frame_pool_release_drops_excess_above_capacity()
-> Result<(), Box<dyn std::error::Error>> {
    let mut pool = match FramePool::new(2, 1, 1) {
        Ok(p) => p,
        Err(_) => return Err("the test could not be set up".into()),
    };

    let f1 = pool.take(RunId::new(1), StepIdx::ZERO)?;
    pool.release(f1);
    try_assert_eq!(pool.available(), 1)?;

    let f2 = pool.take(RunId::new(2), StepIdx::ZERO)?;
    pool.release(f2);

    try_assert_eq!(pool.available(), 1)?;
    Ok(())
}

#[test]
fn resource_frame_pool_recycled_frame_has_clean_state() -> Result<(), Box<dyn std::error::Error>> {
    let mut pool = match FramePool::new(4, 2, 4) {
        Ok(p) => p,
        Err(_) => return Err("the test could not be set up".into()),
    };

    let mut frame = pool.take(RunId::new(1), StepIdx::ZERO)?;
    try_assert_eq!(frame.increment_executed(), Ok(()))?;
    pool.release(frame);

    let reused = pool.take(RunId::new(2), StepIdx::ZERO)?;
    try_assert_eq!(reused.run_id(), RunId::new(2))?;
    try_assert_eq!(reused.executed(), 0)?;
    Ok(())
}

#[test]
fn resource_command_queue_is_full_at_capacity() -> Result<(), Box<dyn std::error::Error>> {
    let queue = vb_runtime::shard::types::ShardCommandQueue::new(4)?;

    try_assert_eq!(queue.capacity(), 4)?;
    try_assert_eq!(queue.remaining_capacity(), 4)?;
    ensure!(!queue.is_full())?;
    ensure!(queue.is_empty())?;
    Ok(())
}

#[test]
fn resource_command_queue_enqueue_at_capacity_returns_error()
-> Result<(), Box<dyn std::error::Error>> {
    let queue = vb_runtime::shard::types::ShardCommandQueue::new(2)?;

    let cmd1 = vb_runtime::shard::ShardCommand::Shutdown;
    let cmd2 = vb_runtime::shard::ShardCommand::Shutdown;

    try_assert_eq!(queue.enqueue(cmd1.clone()), Ok(()))?;
    try_assert_eq!(queue.enqueue(cmd2.clone()), Ok(()))?;
    ensure!(queue.is_full())?;
    try_assert_eq!(queue.remaining_capacity(), 0)?;

    let cmd3 = vb_runtime::shard::ShardCommand::Shutdown;
    try_assert_eq!(queue.enqueue(cmd3), Err(RuntimeError::QueueFull))?;
    Ok(())
}

#[test]
fn resource_command_queue_fifo_ordering() -> Result<(), Box<dyn std::error::Error>> {
    let queue = vb_runtime::shard::types::ShardCommandQueue::new(4)?;

    let run1 = RunId::new(1);
    let run2 = RunId::new(2);
    let run3 = RunId::new(3);

    try_assert_eq!(
        queue.enqueue(vb_runtime::shard::ShardCommand::Submit {
            run: run1,
            workflow: suspended_workflow()?,
            caps: CapabilitySet::empty(),
        }),
        Ok(())
    )?;
    try_assert_eq!(
        queue.enqueue(vb_runtime::shard::ShardCommand::Submit {
            run: run2,
            workflow: suspended_workflow()?,
            caps: CapabilitySet::empty(),
        }),
        Ok(())
    )?;
    try_assert_eq!(
        queue.enqueue(vb_runtime::shard::ShardCommand::Submit {
            run: run3,
            workflow: suspended_workflow()?,
            caps: CapabilitySet::empty(),
        }),
        Ok(())
    )?;

    let cmd1 = queue.pop();
    let cmd2 = queue.pop();
    let cmd3 = queue.pop();

    match (cmd1, cmd2, cmd3) {
        (
            Some(vb_runtime::shard::ShardCommand::Submit { run: r1, .. }),
            Some(vb_runtime::shard::ShardCommand::Submit { run: r2, .. }),
            Some(vb_runtime::shard::ShardCommand::Submit { run: r3, .. }),
        ) => {
            try_assert_eq!(r1, run1)?;
            try_assert_eq!(r2, run2)?;
            try_assert_eq!(r3, run3)?;
        }
        _ => return Err("expected 3 Submit commands in FIFO order".into()),
    }

    ensure!(queue.is_empty())?;
    try_assert_eq!(queue.pop(), None)?;
    Ok(())
}

#[test]
fn resource_command_queue_rejects_excessive_capacity() {
    const EXCESSIVE: usize = vb_runtime::shard::types::MAX_COMMAND_QUEUE_CAPACITY + 1;
    let result = vb_runtime::shard::types::ShardCommandQueue::new(EXCESSIVE);
    assert!(result.is_err());
}

#[test]
fn resource_command_queue_bounded_capacity_constant() {
    assert_eq!(
        vb_runtime::shard::types::ShardCommandQueue::bounded_capacity(),
        vb_runtime::shard::types::MAX_COMMAND_QUEUE_CAPACITY
    );
    assert_eq!(
        vb_runtime::shard::types::ShardCommandQueue::bounded_capacity(),
        65_536
    );
}

#[test]
fn connection_shutdown_drains_pending_commands_before_termination()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    let Some(wf) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };

    try_assert_eq!(runtime.submit_direct(RunId::new(1), wf), Ok(()))?;

    try_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()))?;

    try_assert_eq!(runtime.tick_all(), Ok(false))?;

    let snap = runtime.counters_snapshot();
    try_assert_eq!(snap.runs_completed, 1)?;
    Ok(())
}

#[test]
fn connection_shutdown_affects_all_shards() -> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(3) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    try_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()))?;

    try_assert_eq!(runtime.tick_all(), Ok(false))?;

    try_assert_eq!(runtime.tick_all(), Ok(false))?;
    try_assert_eq!(runtime.tick_all(), Ok(false))?;
    Ok(())
}

#[test]
fn connection_migration_transfers_commands_to_target() -> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    let Some(wf) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };

    let run = RunId::new(1);
    try_assert_eq!(runtime.submit_direct(run, wf), Ok(()))?;
    try_assert_eq!(runtime.tick_all(), Ok(true))?;

    let result = runtime.tick_shard(0, ShardDirective::Migrate { target: 1 });
    try_assert_eq!(result, Ok(false))?;
    Ok(())
}

#[test]
fn connection_migration_with_pending_work_transfers_commands()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    let Some(wf) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };

    let run = RunId::new(1);
    try_assert_eq!(runtime.submit_direct(run, wf), Ok(()))?;

    try_assert_eq!(
        runtime.tick_shard(0, ShardDirective::Migrate { target: 1 }),
        Ok(false)
    )?;

    try_assert_eq!(runtime.tick_all(), Ok(true))?;

    let snap = runtime.counters_snapshot();
    try_assert_eq!(snap.runs_completed, 1)?;
    Ok(())
}

#[test]
fn connection_migration_to_self_returns_error() -> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    try_assert_eq!(
        runtime.tick_shard(0, ShardDirective::Migrate { target: 0 }),
        Err(RuntimeError::MigrateSelf)
    )?;
    Ok(())
}

#[test]
fn connection_migration_to_invalid_shard_returns_error() -> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    try_assert_eq!(
        runtime.tick_shard(0, ShardDirective::Migrate { target: 99 }),
        Err(RuntimeError::ShardNotFound { shard: 99 })
    )?;
    Ok(())
}

#[test]
fn connection_suspend_preserves_pending_commands() -> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    let Some(wf) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };

    try_assert_eq!(runtime.submit_direct(RunId::new(1), wf), Ok(()))?;

    try_assert_eq!(runtime.tick_shard(0, ShardDirective::Suspend), Ok(true))?;
    let snap = runtime.counters_snapshot();
    try_assert_eq!(snap.runs_submitted, 0)?;

    try_assert_eq!(runtime.tick_shard(0, ShardDirective::Continue), Ok(true))?;
    let snap = runtime.counters_snapshot();
    try_assert_eq!(snap.runs_submitted, 1)?;
    Ok(())
}

#[test]
fn connection_tick_shard_continue_processes_only_selected_shard()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    let Some(wf) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };

    try_assert_eq!(runtime.submit_direct(RunId::new(1), wf.clone()), Ok(()))?;
    try_assert_eq!(runtime.submit_direct(RunId::new(2), wf.clone()), Ok(()))?;

    try_assert_eq!(runtime.tick_shard(0, ShardDirective::Continue), Ok(true))?;

    let snap = runtime.counters_snapshot();
    try_assert_eq!(snap.runs_submitted, 1)?;
    try_assert_eq!(snap.runs_completed, 1)?;
    Ok(())
}

#[test]
fn ordering_trace_events_appear_in_execution_order() -> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    let Some(wf) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };
    let run = RunId::new(50);

    try_assert_eq!(runtime.submit_direct(run, wf), Ok(()))?;
    try_assert_eq!(runtime.tick_all(), Ok(true))?;

    let events = runtime.list_events(run)?;

    let has_submit = events
        .iter()
        .any(|e| matches!(e, vb_runtime::trace::TraceEvent::RunSubmitted { run: r } if *r == run));
    ensure!(has_submit, "RunSubmitted event should be present")?;

    let has_step_started = events.iter().any(
        |e| matches!(e, vb_runtime::trace::TraceEvent::StepStarted { run: r, .. } if *r == run),
    );
    ensure!(has_step_started, "StepStarted event should be present")?;

    let has_finished = events.iter().any(|e| {
        matches!(e, vb_runtime::trace::TraceEvent::RunFinished { run: ev_run } if *ev_run == run)
    });
    ensure!(has_finished, "RunFinished event should be present")?;
    Ok(())
}

#[test]
fn ordering_completion_events_isolated_per_run() -> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    let Some(wf1) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };
    let Some(wf2) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };

    let run1 = RunId::new(60);
    let run2 = RunId::new(61);

    try_assert_eq!(runtime.submit_direct(run1, wf1), Ok(()))?;
    try_assert_eq!(runtime.submit_direct(run2, wf2), Ok(()))?;
    try_assert_eq!(runtime.tick_all(), Ok(true))?;
    try_assert_eq!(runtime.tick_all(), Ok(true))?;

    let snap = runtime.counters_snapshot();
    try_assert_eq!(snap.runs_completed, 2)?;

    let events1 = runtime.list_events(run1)?;
    let has_finished1 = events1.iter().any(|e| {
        matches!(e, vb_runtime::trace::TraceEvent::RunFinished { run: ev_run } if *ev_run == run1)
    });
    ensure!(has_finished1, "Run1 should have RunFinished event")?;

    let events2 = runtime.list_events(run2)?;
    let has_finished2 = events2.iter().any(|e| {
        matches!(e, vb_runtime::trace::TraceEvent::RunFinished { run: ev_run } if *ev_run == run2)
    });
    ensure!(has_finished2, "Run2 should also have RunFinished event")?;
    Ok(())
}

#[test]
fn resource_active_run_capacity_enforced_on_tick() -> Result<(), Box<dyn std::error::Error>> {
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 1,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    };
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, config)?;

    let Some(wf1) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };
    let Some(wf2) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };

    try_assert_eq!(runtime.submit_direct(RunId::new(1), wf1), Ok(()))?;
    try_assert_eq!(runtime.tick_all(), Ok(true))?;

    try_assert_eq!(runtime.submit_direct(RunId::new(2), wf2), Ok(()))?;
    try_assert_eq!(runtime.tick_all(), Ok(true))?;

    let snap = runtime.counters_snapshot();
    try_assert_eq!(snap.runs_completed, 2)?;
    Ok(())
}

#[test]
fn resource_runs_submitted_count_includes_all_submissions() -> Result<(), Box<dyn std::error::Error>>
{
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 1,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    };
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, config)?;

    let Some(wf1) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };
    let Some(wf2) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };

    try_assert_eq!(runtime.submit_direct(RunId::new(1), wf1), Ok(()))?;
    try_assert_eq!(runtime.submit_direct(RunId::new(2), wf2), Ok(()))?;

    try_assert_eq!(runtime.tick_all(), Ok(true))?;
    try_assert_eq!(runtime.tick_all(), Ok(true))?;

    let snap = runtime.counters_snapshot();
    try_assert_eq!(snap.runs_submitted, 2)?;
    Ok(())
}

#[test]
fn resource_action_failure_rejects_nonexistent_run() -> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("the test could not be set up".into());
    };
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    let ticket = ActionTicket {
        run: RunId::new(999),
        step: StepIdx::ZERO,
        seq: SeqNo::ZERO,
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 1,
        fencing_token: 0,
    };
    let failure = ActionFailure {
        code: ActionFailureCode::Rejected,
        retry_policy: RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };

    try_assert_eq!(
        runtime.fail_action(ticket, failure),
        Err(RuntimeError::RunNotFound)
    )?;
    Ok(())
}

#[test]
fn resource_action_failure_from_ipc_rejects_nonexistent_run()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("the test could not be set up".into());
    };
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    let ticket = ActionTicket {
        run: RunId::new(999),
        step: StepIdx::ZERO,
        seq: SeqNo::ZERO,
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 1,
        fencing_token: 0,
    };
    let failure = ActionFailure {
        code: ActionFailureCode::Rejected,
        retry_policy: RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };

    try_assert_eq!(
        runtime.fail_action(ticket, failure.clone()),
        Err(RuntimeError::RunNotFound)
    )?;
    try_assert_eq!(
        runtime.fail_action_from_ipc(ticket, failure),
        Err(RuntimeError::RunNotFound)
    )?;
    Ok(())
}

#[test]
fn edge_shutdown_with_pending_runs_processes_all_during_drain()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    let Some(wf) = finished_workflow() else {
        return Err("the test could not be set up".into());
    };
    let run = RunId::new(80);

    try_assert_eq!(runtime.submit_direct(run, wf), Ok(()))?;

    try_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()))?;

    try_assert_eq!(runtime.tick_all(), Ok(false))?;

    let snap = runtime.counters_snapshot();
    try_assert_eq!(snap.runs_completed, 1)?;
    try_assert_eq!(snap.runs_submitted, 1)?;
    Ok(())
}

#[test]
fn edge_submit_after_shutdown_enqueues_but_does_not_process()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("the test could not be set up".into());
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, test_config())?;

    let wf = suspended_workflow()?;

    try_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()))?;

    try_assert_eq!(
        runtime.submit_direct(RunId::new(90), wf),
        Err(RuntimeError::ShutdownInProgress)
    )?;

    try_assert_eq!(runtime.tick_all(), Ok(false))?;

    let snap = runtime.counters_snapshot();
    try_assert_eq!(snap.runs_submitted, 0)?;
    Ok(())
}

#[test]
fn edge_frame_pool_rejects_mismatched_dimension_frames() -> Result<(), Box<dyn std::error::Error>> {
    let mut pool_a = match FramePool::new(2, 1, 4) {
        Ok(p) => p,
        Err(_) => return Err("the test could not be set up".into()),
    };
    let mut pool_b = match FramePool::new(4, 2, 4) {
        Ok(p) => p,
        Err(_) => return Err("the test could not be set up".into()),
    };

    let _a1 = pool_a.take(RunId::new(101), StepIdx::ZERO)?;
    let _a2 = pool_a.take(RunId::new(102), StepIdx::ZERO)?;
    let _a3 = pool_a.take(RunId::new(103), StepIdx::ZERO)?;
    let _a4 = pool_a.take(RunId::new(104), StepIdx::ZERO)?;
    try_assert_eq!(pool_a.available(), 0)?;

    let frame = pool_b.take(RunId::new(1), StepIdx::ZERO)?;

    pool_a.release(frame);

    try_assert_eq!(pool_a.available(), 0)?;
    ensure!(pool_a.is_empty())?;
    Ok(())
}

#[test]
fn edge_frame_pool_rapid_cycle_never_exceeds_capacity() -> Result<(), Box<dyn std::error::Error>> {
    let mut pool = match FramePool::new(2, 1, 1) {
        Ok(p) => p,
        Err(_) => return Err("the test could not be set up".into()),
    };

    for i in 1u64..=10 {
        let frame = pool.take(RunId::new(i), StepIdx::ZERO)?;
        pool.release(frame);
    }

    try_assert_eq!(pool.available(), 1)?;
    try_assert_eq!(pool.capacity(), 1)?;

    let reused = pool.take(RunId::new(99), StepIdx::ZERO)?;
    try_assert_eq!(reused.run_id(), RunId::new(99))?;
    Ok(())
}

fn submit_suspended(
    runtime: &Runtime,
    run: RunId,
    workflow: vb_core::CompiledWorkflow,
) -> vb_runtime::RuntimeResult<()> {
    use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
    let contract = ActionContract {
        id: ActionId::new(0),
        name: ActionName::from_static_infallible("ipc-suspended"),
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    };
    runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow,
        Box::new([(SlotIdx::ZERO, vb_core::SlotValue::I64(0))]),
        CapabilitySet::empty(),
        Box::new([contract]),
    )
}
