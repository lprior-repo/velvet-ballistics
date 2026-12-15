use vb_core::action::{
    ActionContract, ActionName, ActionOutputReady, Idempotency, RetryPolicy, RetrySafety,
    SideEffect,
};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{RunId, StepIdx};
use vb_core::policy::RuntimePolicy;
use vb_core::value::Taint;

use crate::runtime::Runtime;
use crate::shard::ShardDirective;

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
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn runtime_config() -> ShardConfig {
    ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    }
}

fn contract_required_capability(action: ActionId) -> Capability {
    Capability::new("__contract_required__".into(), action)
}

fn action_contract(action: ActionId, input_slots: u16, output_slots: u16) -> ActionContract {
    ActionContract {
        id: action,
        name: ActionName::from_static_infallible("test-action"),
        input_slot_count: input_slots,
        output_slot_count: output_slots,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([contract_required_capability(action)]),
    }
}

fn action_contracts_through(
    action: ActionId,
    input_slots: u16,
    output_slots: u16,
) -> Box<[ActionContract]> {
    let target = action.get();
    let mut contracts = Vec::with_capacity(usize::from(target).saturating_add(1));
    let mut id = 0u16;
    loop {
        let current = ActionId::new(id);
        if id == target {
            contracts.push(action_contract(current, input_slots, output_slots));
            break;
        }
        contracts.push(action_contract(current, 0, 0));
        id = id.saturating_add(1);
    }
    contracts.into_boxed_slice()
}

fn action_grants(action: ActionId) -> CapabilitySet {
    let mut grants = Vec::new();
    for i in 0..=action.get() {
        grants.push(contract_required_capability(ActionId::new(i)));
    }
    CapabilitySet::from_grants(grants.into_boxed_slice())
}

fn encoded_len(value: &SlotValue) -> u32 {
    let Ok(bytes) = postcard::to_allocvec(value) else {
        return u32::MAX;
    };
    let Ok(len) = u32::try_from(bytes.len()) else {
        return u32::MAX;
    };
    len
}

fn submit_suspended(
    runtime: &Runtime,
    run: RunId,
    wf: vb_core::workflow::CompiledWorkflow,
) -> crate::RuntimeResult<()> {
    let action = ActionId::new(0);
    runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        wf,
        Box::from([(SlotIdx::new(0), SlotValue::I64(0))]),
        action_grants(action),
        action_contracts_through(action, 1, 0),
    )
}

fn submit_action_then_finish(
    runtime: &Runtime,
    run: RunId,
    wf: vb_core::workflow::CompiledWorkflow,
) -> crate::RuntimeResult<()> {
    let action = ActionId::new(7);
    runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        wf,
        Box::from([(SlotIdx::new(0), SlotValue::I64(0))]),
        action_grants(action),
        action_contracts_through(action, 1, 1),
    )
}

#[test]
fn shard_directive_continue_equals_continue() {
    let a = ShardDirective::Continue;
    let b = ShardDirective::Continue;
    assert_eq!(a, b);
}

#[test]
fn shard_directive_suspend_equals_suspend() {
    let a = ShardDirective::Suspend;
    let b = ShardDirective::Suspend;
    assert_eq!(a, b);
}

#[test]
fn shard_directive_migrate_with_same_target_equals() {
    let a = ShardDirective::Migrate { target: 1 };
    let b = ShardDirective::Migrate { target: 1 };
    assert_eq!(a, b);
}

#[test]
fn shard_directive_migrate_with_different_targets_not_equals() {
    let a = ShardDirective::Migrate { target: 1 };
    let b = ShardDirective::Migrate { target: 2 };
    assert_ne!(a, b);
}

#[test]
fn shard_directive_shutdown_equals_shutdown() {
    let a = ShardDirective::Shutdown;
    let b = ShardDirective::Shutdown;
    assert_eq!(a, b);
}

#[test]
fn shard_directive_continue_not_equals_suspend() {
    assert_ne!(ShardDirective::Continue, ShardDirective::Suspend);
}

#[test]
fn shard_directive_continue_not_equals_migrate() {
    assert_ne!(
        ShardDirective::Continue,
        ShardDirective::Migrate { target: 0 }
    );
}

#[test]
fn shard_directive_continue_not_equals_shutdown() {
    assert_ne!(ShardDirective::Continue, ShardDirective::Shutdown);
}

#[test]
fn shard_directive_suspend_not_equals_migrate() {
    assert_ne!(
        ShardDirective::Suspend,
        ShardDirective::Migrate { target: 0 }
    );
}

#[test]
fn shard_directive_suspend_not_equals_shutdown() {
    assert_ne!(ShardDirective::Suspend, ShardDirective::Shutdown);
}

#[test]
fn shard_directive_migrate_not_equals_shutdown() {
    assert_ne!(
        ShardDirective::Migrate { target: 0 },
        ShardDirective::Shutdown
    );
}

#[test]
fn shard_directive_continue_is_alive() {
    assert_eq!(ShardDirective::Continue.is_alive(), true);
}

#[test]
fn shard_directive_suspend_is_alive() {
    assert_eq!(ShardDirective::Suspend.is_alive(), true);
}

#[test]
fn shard_directive_migrate_is_alive() {
    assert_eq!(ShardDirective::Migrate { target: 1 }.is_alive(), true);
}

#[test]
fn shard_directive_shutdown_is_not_alive() {
    assert_eq!(ShardDirective::Shutdown.is_alive(), false);
}

#[test]
fn shard_directive_debug_format_continue() {
    let directive = ShardDirective::Continue;
    let debug = format!("{:?}", directive);
    assert!(debug.contains("Continue"));
}

#[test]
fn shard_directive_debug_format_suspend() {
    let directive = ShardDirective::Suspend;
    let debug = format!("{:?}", directive);
    assert!(debug.contains("Suspend"));
}

#[test]
fn shard_directive_debug_format_migrate() {
    let directive = ShardDirective::Migrate { target: 42 };
    let debug = format!("{:?}", directive);
    assert!(debug.contains("Migrate"));
    assert!(debug.contains("42"));
}

#[test]
fn shard_directive_debug_format_shutdown() {
    let directive = ShardDirective::Shutdown;
    let debug = format!("{:?}", directive);
    assert!(debug.contains("Shutdown"));
}

#[test]
fn runtime_tick_shard_continue_processes_all_pending_commands()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    let Some(wf1) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(wf2) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };

    let run1 = RunId::new(1);
    let run2 = RunId::new(2);

    proptest::prop_assert_eq!(submit_suspended(&runtime, run1, wf1), Ok(()));
    proptest::prop_assert_eq!(submit_suspended(&runtime, run2, wf2), Ok(()));

    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Continue), Ok(true));
    proptest::prop_assert_eq!(runtime.tick_shard(1, ShardDirective::Continue), Ok(true));

    let metrics = runtime.collect_metrics();
    proptest::prop_assert_eq!(metrics.shards[0].command_queue_depth, 0);
    proptest::prop_assert_eq!(metrics.shards[1].command_queue_depth, 0);
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 2);
    Ok(())
}

#[test]
fn runtime_tick_shard_continue_returns_ok_true_with_empty_queue()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    let initial_snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(initial_snap.runs_submitted, 0);
    proptest::prop_assert_eq!(initial_snap.runs_completed, 0);
    proptest::prop_assert_eq!(initial_snap.steps_executed, 0);

    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Continue), Ok(true));

    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 0);
    proptest::prop_assert_eq!(snap.runs_completed, 0);
    proptest::prop_assert_eq!(snap.steps_executed, 0);
    Ok(())
}

#[test]
fn runtime_tick_shard_continue_processes_action_then_finish_workflow()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    let Some(wf) = action_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(10);

    proptest::prop_assert_eq!(submit_action_then_finish(&runtime, run, wf), Ok(()));

    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Continue), Ok(true));

    let Some(ticket) = runtime.lookup_pending_action_ticket(run, 0) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "expected a pending action ticket for the submitted run",
        ));
    };
    let output_value = SlotValue::I64(99);
    let output = ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value: output_value,
        taint: Taint::Clean,
        encoded_len: encoded_len(&output_value),
    };
    proptest::prop_assert_eq!(runtime.complete_action_with_output(ticket, output), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Continue), Ok(true));

    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 1);
    proptest::prop_assert_eq!(snap.runs_completed, 1);
    proptest::prop_assert_eq!(snap.steps_executed, 2);
    Ok(())
}

#[test]
fn runtime_tick_shard_suspend_skips_all_command_processing() -> proptest::test_runner::TestCaseResult
{
    let Some(shard_count) = std::num::NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(20);

    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));

    let before_snap = runtime.counters_snapshot();
    let runs_before = before_snap.runs_submitted;

    let Some(wf2) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run2 = RunId::new(21);
    proptest::prop_assert_eq!(submit_suspended(&runtime, run2, wf2), Ok(()));
    let depth_before = runtime.collect_metrics().shards[0].command_queue_depth;
    proptest::prop_assert_eq!(depth_before, 1);

    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Suspend), Ok(true));

    let after_snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(after_snap.runs_submitted, runs_before);
    proptest::prop_assert_eq!(
        runtime.collect_metrics().shards[0].command_queue_depth,
        depth_before
    );

    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Continue), Ok(true));
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, runs_before + 1);
    Ok(())
}

#[test]
fn runtime_tick_shard_suspend_preserves_command_queue_depth()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(30);

    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    let depth_before = runtime.collect_metrics().shards[0].command_queue_depth;
    proptest::prop_assert_eq!(depth_before, 1);

    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Suspend), Ok(true));

    let depth_after = runtime.collect_metrics().shards[0].command_queue_depth;
    proptest::prop_assert_eq!(depth_before, depth_after);
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 0);

    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Continue), Ok(true));
    proptest::prop_assert_eq!(runtime.collect_metrics().shards[0].command_queue_depth, 0);
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 1);
    Ok(())
}

#[test]
fn runtime_tick_shard_suspend_idempotent_on_idle_shard() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Suspend), Ok(true));

    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 0);
    proptest::prop_assert_eq!(snap.steps_executed, 0);
    proptest::prop_assert_eq!(snap.runs_completed, 0);
    proptest::prop_assert_eq!(snap.runs_failed, 0);
    Ok(())
}

#[test]
fn runtime_tick_shard_suspend_does_not_advance_resumed_run() -> proptest::test_runner::TestCaseResult
{
    let Some(shard_count) = std::num::NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(40);

    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));

    let steps_before = runtime.counters_snapshot().steps_executed;
    let snap_before = runtime.snapshot_run(run, 1);
    proptest::prop_assert!(matches!(
        snap_before,
        Ok(crate::shard::InspectResponse::Found(_))
    ));

    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Suspend), Ok(true));

    proptest::prop_assert_eq!(runtime.counters_snapshot().steps_executed, steps_before);
    let snap_after = runtime.snapshot_run(run, 2);
    proptest::prop_assert!(matches!(
        snap_after,
        Ok(crate::shard::InspectResponse::Found(_))
    ));
    Ok(())
}

#[test]
fn runtime_tick_shard_migrate_transfers_actions_to_target_shard()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(50);

    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));

    let metrics_before = runtime.collect_metrics();
    let shard0_depth_before = metrics_before.shards[0].command_queue_depth;
    let shard1_depth_before = metrics_before.shards[1].command_queue_depth;
    proptest::prop_assert_eq!(shard0_depth_before, 1);
    proptest::prop_assert_eq!(shard1_depth_before, 0);

    proptest::prop_assert_eq!(
        runtime.tick_shard(0, ShardDirective::Migrate { target: 1 }),
        Ok(false)
    );

    let metrics_after = runtime.collect_metrics();
    let shard0_depth_after = metrics_after.shards[0].command_queue_depth;
    let shard1_depth_after = metrics_after.shards[1].command_queue_depth;

    proptest::prop_assert_eq!(shard0_depth_after, 0);
    proptest::prop_assert!(shard1_depth_after > shard1_depth_before);

    proptest::prop_assert_eq!(runtime.tick_shard(1, ShardDirective::Continue), Ok(true));
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 1);
    Ok(())
}

#[test]
fn runtime_tick_shard_migrate_rejects_self_migrate() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(60);

    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));

    proptest::prop_assert_eq!(
        runtime.tick_shard(0, ShardDirective::Migrate { target: 0 }),
        Err(RuntimeError::MigrateSelf)
    );

    let metrics = runtime.collect_metrics();
    let depth = metrics.shards[0].command_queue_depth;
    proptest::prop_assert_eq!(depth, 1);
    Ok(())
}

#[test]
fn runtime_tick_shard_migrate_rejects_invalid_target() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    proptest::prop_assert_eq!(
        runtime.tick_shard(0, ShardDirective::Migrate { target: 99 }),
        Err(RuntimeError::ShardNotFound { shard: 99 })
    );

    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 0);
    Ok(())
}

#[test]
fn runtime_tick_shard_migrate_idempotent_on_empty_source() -> proptest::test_runner::TestCaseResult
{
    let Some(shard_count) = std::num::NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    let metrics_before = runtime.collect_metrics();
    let shard0_before = metrics_before.shards[0].command_queue_depth;
    let shard1_before = metrics_before.shards[1].command_queue_depth;

    proptest::prop_assert_eq!(
        runtime.tick_shard(0, ShardDirective::Migrate { target: 1 }),
        Ok(false)
    );

    let metrics_after = runtime.collect_metrics();
    let shard0_after = metrics_after.shards[0].command_queue_depth;
    let shard1_after = metrics_after.shards[1].command_queue_depth;

    proptest::prop_assert_eq!(shard0_before, shard0_after);
    proptest::prop_assert_eq!(shard1_before, shard1_after);
    Ok(())
}

#[test]
fn runtime_tick_shard_shutdown_drains_remaining_actions() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    let Some(wf) = action_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(70);

    proptest::prop_assert_eq!(submit_action_then_finish(&runtime, run, wf), Ok(()));

    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Shutdown), Ok(false));

    proptest::prop_assert_eq!(runtime.collect_metrics().shards[0].command_queue_depth, 0);
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 1);
    proptest::prop_assert_eq!(snap.runs_completed, 0);

    let Some(ticket) = runtime.lookup_pending_action_ticket(run, 0) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "expected a pending action ticket for the drained run",
        ));
    };
    let output_value = SlotValue::I64(99);
    let output = ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value: output_value,
        taint: Taint::Clean,
        encoded_len: encoded_len(&output_value),
    };
    proptest::prop_assert_eq!(
        runtime.complete_action_with_output(ticket, output),
        Err(RuntimeError::ShutdownInProgress)
    );
    Ok(())
}

#[test]
fn runtime_tick_shard_shutdown_idempotent() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(80);

    proptest::prop_assert_eq!(runtime.submit_direct(run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(false));

    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Shutdown), Ok(false));

    let result = runtime.tick_all();
    proptest::prop_assert_eq!(result, Ok(false));
    Ok(())
}

#[test]
fn runtime_tick_shard_shutdown_returns_false_on_dead_shard_continue_rejected()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(90);

    proptest::prop_assert_eq!(runtime.submit_direct(run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(false));

    let result = runtime.tick_shard(0, ShardDirective::Continue);

    proptest::prop_assert_eq!(&result, &Ok(false));
    proptest::prop_assert_ne!(result, Ok(true));
    Ok(())
}

#[test]
fn runtime_tick_shard_invalid_shard_index_returns_error() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    proptest::prop_assert_eq!(
        runtime.tick_shard(5, ShardDirective::Continue),
        Err(RuntimeError::ShardNotFound { shard: 5 })
    );
    Ok(())
}

#[test]
fn runtime_tick_shard_with_zero_shard_count_returns_ok_on_valid_index()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Continue), Ok(true));

    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 0);
    proptest::prop_assert_eq!(snap.steps_executed, 0);
    Ok(())
}

#[test]
fn runtime_tick_shard_all_directives_via_public_api_e2e() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(4) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };

    let run0 = RunId::new(100);
    let run1 = RunId::new(101);
    let run2 = RunId::new(102);
    let run3 = RunId::new(103);

    proptest::prop_assert_eq!(submit_suspended(&runtime, run0, wf.clone()), Ok(()));
    proptest::prop_assert_eq!(submit_suspended(&runtime, run1, wf.clone()), Ok(()));
    proptest::prop_assert_eq!(submit_suspended(&runtime, run2, wf.clone()), Ok(()));
    proptest::prop_assert_eq!(submit_suspended(&runtime, run3, wf.clone()), Ok(()));
    proptest::prop_assert_eq!(runtime.collect_metrics().shards[0].command_queue_depth, 1);
    proptest::prop_assert_eq!(runtime.collect_metrics().shards[1].command_queue_depth, 1);
    proptest::prop_assert_eq!(runtime.collect_metrics().shards[2].command_queue_depth, 1);
    proptest::prop_assert_eq!(runtime.collect_metrics().shards[3].command_queue_depth, 1);

    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Continue), Ok(true));
    proptest::prop_assert_eq!(
        runtime.tick_shard(1, ShardDirective::Migrate { target: 2 }),
        Ok(false)
    );
    proptest::prop_assert_eq!(runtime.tick_shard(3, ShardDirective::Suspend), Ok(true));
    proptest::prop_assert_eq!(runtime.tick_shard(2, ShardDirective::Shutdown), Ok(false));

    let metrics = runtime.collect_metrics();
    proptest::prop_assert_eq!(metrics.shards[0].command_queue_depth, 0);
    proptest::prop_assert_eq!(metrics.shards[1].command_queue_depth, 0);
    proptest::prop_assert_eq!(metrics.shards[2].command_queue_depth, 0);
    proptest::prop_assert_eq!(metrics.shards[3].command_queue_depth, 1);
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 3);
    proptest::prop_assert_eq!(snap.runs_completed, 0);

    proptest::prop_assert_eq!(runtime.tick_shard(3, ShardDirective::Continue), Ok(true));
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 4);
    proptest::prop_assert_eq!(runtime.collect_metrics().shards[3].command_queue_depth, 0);
    Ok(())
}

#[test]
fn runtime_tick_shard_concurrent_migrate_and_continue_e2e() -> proptest::test_runner::TestCaseResult
{
    let Some(shard_count) = std::num::NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run0 = RunId::new(200);
    let run1 = RunId::new(202);

    proptest::prop_assert_eq!(submit_suspended(&runtime, run0, wf.clone()), Ok(()));
    proptest::prop_assert_eq!(submit_suspended(&runtime, run1, wf.clone()), Ok(()));
    proptest::prop_assert_eq!(runtime.collect_metrics().shards[0].command_queue_depth, 2);
    proptest::prop_assert_eq!(runtime.collect_metrics().shards[1].command_queue_depth, 0);

    proptest::prop_assert_eq!(
        runtime.tick_shard(0, ShardDirective::Migrate { target: 1 }),
        Ok(false)
    );
    proptest::prop_assert_eq!(runtime.collect_metrics().shards[0].command_queue_depth, 0);
    proptest::prop_assert_eq!(runtime.collect_metrics().shards[1].command_queue_depth, 2);
    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Continue), Ok(true));
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 0);
    proptest::prop_assert_eq!(runtime.tick_shard(1, ShardDirective::Continue), Ok(true));
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 1);
    proptest::prop_assert_eq!(runtime.tick_shard(1, ShardDirective::Continue), Ok(true));

    let metrics = runtime.collect_metrics();
    proptest::prop_assert_eq!(metrics.shards[0].command_queue_depth, 0);
    proptest::prop_assert_eq!(metrics.shards[1].command_queue_depth, 0);
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 2);
    Ok(())
}

#[test]
fn runtime_tick_shard_random_directive_does_not_panic() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(4) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Continue), Ok(true));
    proptest::prop_assert_eq!(runtime.tick_shard(1, ShardDirective::Suspend), Ok(true));
    proptest::prop_assert_eq!(
        runtime.tick_shard(2, ShardDirective::Cancel),
        Err(RuntimeError::UnsupportedOperation {
            operation: "tick_shard_cancel"
        })
    );
    proptest::prop_assert_eq!(
        runtime.tick_shard(2, ShardDirective::Barrier),
        Err(RuntimeError::UnsupportedOperation {
            operation: "tick_shard_barrier"
        })
    );
    proptest::prop_assert_eq!(
        runtime.tick_shard(2, ShardDirective::Migrate { target: 3 }),
        Ok(false)
    );
    proptest::prop_assert_eq!(
        runtime.tick_shard(2, ShardDirective::Migrate { target: 2 }),
        Err(RuntimeError::MigrateSelf)
    );
    proptest::prop_assert_eq!(runtime.tick_shard(3, ShardDirective::Shutdown), Ok(false));

    proptest::prop_assert_eq!(
        runtime.tick_shard(4, ShardDirective::Continue),
        Err(RuntimeError::ShardNotFound { shard: 4 })
    );

    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 0);
    Ok(())
}

#[test]
fn runtime_tick_shard_migrate_preserves_run_identity() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run1 = RunId::new(300);
    let run2 = RunId::new(302);

    proptest::prop_assert_eq!(submit_suspended(&runtime, run1, wf.clone()), Ok(()));
    proptest::prop_assert_eq!(submit_suspended(&runtime, run2, wf.clone()), Ok(()));
    proptest::prop_assert_eq!(runtime.collect_metrics().shards[0].command_queue_depth, 2);

    proptest::prop_assert_eq!(
        runtime.tick_shard(0, ShardDirective::Migrate { target: 1 }),
        Ok(false)
    );
    proptest::prop_assert_eq!(runtime.collect_metrics().shards[0].command_queue_depth, 0);
    proptest::prop_assert_eq!(runtime.collect_metrics().shards[1].command_queue_depth, 2);

    proptest::prop_assert_eq!(runtime.tick_shard(1, ShardDirective::Continue), Ok(true));
    proptest::prop_assert_eq!(runtime.tick_shard(1, ShardDirective::Continue), Ok(true));

    let active = runtime.list_active_runs(10, None);
    let run_ids: Vec<_> = active.iter().map(|s| s.run_id).collect();
    proptest::prop_assert!(run_ids.contains(&run1));
    proptest::prop_assert!(run_ids.contains(&run2));
    proptest::prop_assert_eq!(run_ids.len(), 2);
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 2);
    Ok(())
}

#[test]
fn runtime_tick_shard_shutdown_is_stable_idempotent() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(400);

    proptest::prop_assert_eq!(runtime.submit_direct(run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(false));

    let snap1 = runtime.counters_snapshot();
    let metrics1 = runtime.collect_metrics();

    for _ in 0..5 {
        proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Shutdown), Ok(false));
    }

    let snap2 = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap1.runs_completed, snap2.runs_completed);
    proptest::prop_assert_eq!(snap1.runs_submitted, snap2.runs_submitted);
    let metrics2 = runtime.collect_metrics();
    proptest::prop_assert_eq!(
        metrics1.shards[0].command_queue_depth,
        metrics2.shards[0].command_queue_depth
    );
    Ok(())
}

#[test]
fn tick_shard_error_shard_not_found_debug() {
    let err = RuntimeError::ShardNotFound { shard: 5 };
    let debug = format!("{:?}", err);
    assert!(debug.contains("ShardNotFound"));
    assert!(debug.contains("5"));
}

#[test]
fn tick_shard_error_migrate_self_debug() {
    let err = RuntimeError::MigrateSelf;
    let debug = format!("{:?}", err);
    assert!(debug.contains("MigrateSelf"));
}

#[test]
fn tick_shard_error_shard_not_found_equality() {
    let a = RuntimeError::ShardNotFound { shard: 1 };
    let b = RuntimeError::ShardNotFound { shard: 1 };
    let c = RuntimeError::ShardNotFound { shard: 2 };
    assert_eq!(a, b);
    assert_ne!(a, c);
}

#[test]
fn tick_shard_error_migrate_self_equality() {
    let a = RuntimeError::MigrateSelf;
    let b = RuntimeError::MigrateSelf;
    assert_eq!(a, b);
}
