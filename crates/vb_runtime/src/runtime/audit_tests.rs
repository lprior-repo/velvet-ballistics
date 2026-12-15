use super::{Runtime, trace_fill_percent, u32_to_f32_exact};
use crate::RuntimeError;
use crate::shard::ShardConfig;
use std::num::NonZeroUsize;
use vb_core::ids::{ActionId, ConstIdx, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::manual_gate::{
    ApproverId, ApproverRole, BoundManualGate, GateBinding, GateDigest, GateId, ManualGate,
    RiskClass, SeparationOfDuties,
};
use vb_core::policy::RuntimePolicy;
use vb_core::value::ConstValue;
use vb_core::workflow::{
    CompiledNode, CompiledNodeKind, CompiledWorkflow, ErrorRouting, NodeContinuation, NodeOutput,
    NodeRouting, ResourceContract, WorkflowParts,
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn waiting_workflow() -> TestResult<CompiledWorkflow> {
    let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::from("runtime_audit_wait"),
        digest: WorkflowDigest::from_bytes([11; 32]),
        nodes: Box::from([
            CompiledNode {
                retry: None,
                id: StepIdx::ZERO,
                output: NodeOutput::Slot(SlotIdx::ZERO),
                routing: NodeRouting {
                    next: NodeContinuation::Step(StepIdx::new(1)),
                    error: ErrorRouting::None,
                },
                kind: CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
            },
            CompiledNode {
                retry: None,
                id: StepIdx::new(1),
                output: NodeOutput::Discard,
                routing: NodeRouting {
                    next: NodeContinuation::Step(StepIdx::new(2)),
                    error: ErrorRouting::None,
                },
                kind: CompiledNodeKind::WaitUntil {
                    deadline_slot: SlotIdx::ZERO,
                },
            },
            CompiledNode {
                retry: None,
                id: StepIdx::new(2),
                output: NodeOutput::Discard,
                routing: NodeRouting {
                    next: NodeContinuation::End,
                    error: ErrorRouting::None,
                },
                kind: CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
            },
        ]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::from([ConstValue::I64(1_000_000)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::new([]),
        resource_contract: ResourceContract::DEFAULT,
    })?;
    Ok(workflow)
}

#[test]
fn u32_to_f32_exact_preserves_small_and_large_values() {
    assert_eq!(u32_to_f32_exact(0).to_bits(), 0.0_f32.to_bits());
    assert_eq!(u32_to_f32_exact(1).to_bits(), 1.0_f32.to_bits());
    assert_eq!(
        u32_to_f32_exact(16_777_215).to_bits(),
        16_777_215.0_f32.to_bits()
    );
    assert_eq!(
        u32_to_f32_exact(16_777_216).to_bits(),
        16_777_216.0_f32.to_bits()
    );
    let mid = 41_943_040_u32;
    let mid_f32 = u32_to_f32_exact(mid);
    assert!(mid_f32.is_finite());
    assert_eq!(mid_f32.to_bits(), 41_943_040.0_f32.to_bits());

    let max_f32 = u32_to_f32_exact(u32::MAX);
    assert!(max_f32.is_finite());
    assert!(max_f32 >= 4_294_967_000.0_f32);
    assert!(max_f32 <= 4_294_967_296.0_f32);
}

#[test]
fn trace_fill_percent_handles_zero_normal_and_large_capacities() {
    assert_eq!(trace_fill_percent(0, 0).to_bits(), 0.0_f32.to_bits());
    assert_eq!(trace_fill_percent(100, 25).to_bits(), 25.0_f32.to_bits());

    let half_max = usize::MAX.checked_shr(1).unwrap_or(0);
    let large_pct = trace_fill_percent(usize::MAX, half_max);
    assert!(large_pct.is_finite());
    assert!((49.0_f32..=51.0_f32).contains(&large_pct));
}

#[test]
fn list_active_runs_returns_lowest_run_ids_across_shards() -> proptest::test_runner::TestCaseResult
{
    let shards = NonZeroUsize::new(2)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("invalid shard count"))?;
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(
        shards,
        ShardConfig {
            policy: RuntimePolicy::Relaxed,
            ..ShardConfig::default()
        },
    )?;
    let workflow = waiting_workflow()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    for id in [4_u64, 2_u64, 1_u64] {
        runtime.submit_direct(RunId::new(id), workflow.clone())?;
    }
    proptest::prop_assert!(runtime.tick_all()?);
    proptest::prop_assert!(runtime.tick_all()?);

    proptest::prop_assert_eq!(runtime.list_active_runs(0, None).len(), 0);
    let limited: Vec<RunId> = runtime
        .list_active_runs(2, None)
        .into_iter()
        .map(|summary| summary.run_id)
        .collect();
    proptest::prop_assert_eq!(limited, vec![RunId::new(1), RunId::new(2)]);
    Ok(())
}

#[test]
fn open_bound_gate_rejects_mismatched_run_id() -> proptest::test_runner::TestCaseResult {
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Relaxed,
            ..ShardConfig::default()
        },
    )?;
    let run = RunId::new(10);
    let other_run = RunId::new(99);
    runtime.submit_direct(
        run,
        waiting_workflow()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?,
    )?;
    proptest::prop_assert!(runtime.tick_all()?);

    let digest = |byte| GateDigest::from_bytes([byte; 32]);
    let requester = ApproverId::new(String::from("requester"))
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("invalid requester"))?;
    let gate = BoundManualGate {
        gate: ManualGate {
            id: GateId::new(7),
            run: other_run,
            action: ActionId::new(0),
            risk: RiskClass::High,
            compensatable: false,
            required_role: ApproverRole::new(String::from("deploy"))
                .ok_or_else(|| proptest::test_runner::TestCaseError::fail("invalid role"))?,
            separation_of_duties: SeparationOfDuties::DistinctFromRequester,
            evidence_bundle_digest: digest(1),
            prompt_digest: digest(2),
            timeout_ms: 1_000,
            escalation_policy_digest: digest(3),
            break_glass_allowed: false,
            approval_reason_required: true,
        },
        binding: GateBinding {
            artifact_digest: digest(4),
            policy_digest: digest(5),
            input_digest: digest(6),
            attempt: 1,
        },
    };
    let result = runtime.open_bound_gate(run, gate, 100, requester);
    proptest::prop_assert_eq!(
        result,
        Err(RuntimeError::GateRunMismatch {
            gate: GateId::new(7),
            expected: run,
            actual: other_run,
        })
    );
    proptest::prop_assert_eq!(
        runtime.pending_boundary_snapshot(64).command_queue_depth(),
        0
    );
    Ok(())
}
