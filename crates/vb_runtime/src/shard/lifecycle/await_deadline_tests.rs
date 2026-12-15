use super::{awaiting_timeout_millis, saturating_await_deadline};
use crate::shard::helpers::timer::{monotonic_now, with_test_time};
use crate::shard::tests::test_fixtures;
use crate::shard::{Shard, ShardCommand, ShardConfig};
use proptest::test_runner::{TestCaseError, TestCaseResult};
use proptest::{prop_assert, prop_assert_eq};
use std::time::Duration;
use vb_core::ids::{ActionId, ConstIdx, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::value::{ConstValue, FiniteF64, SlotValue};
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node,
};

#[test]
fn numeric_delays_saturate_only_on_positive_overflow() -> TestCaseResult {
    for (value, expected) in [
        (-f64::MAX, 0),
        (-1.0, 0),
        (-0.0, 0),
        (0.0, 0),
        (12.75, 12),
        (1_000.0, 1_000),
        (1.0e20, u64::MAX),
        (f64::MAX, u64::MAX),
    ] {
        let slot = SlotValue::F64(FiniteF64::new(value)?);
        prop_assert_eq!(
            awaiting_timeout_millis(&slot),
            expected,
            "value = {}",
            value
        );
    }
    prop_assert_eq!(awaiting_timeout_millis(&SlotValue::I64(i64::MIN)), 0);
    prop_assert_eq!(awaiting_timeout_millis(&SlotValue::I64(0)), 0);
    prop_assert_eq!(awaiting_timeout_millis(&SlotValue::I64(12)), 12);
    Ok(())
}

#[test]
fn deadline_saturates_at_platform_instant_limit() {
    let now = monotonic_now();
    assert_eq!(saturating_await_deadline(now, Duration::ZERO), now);
    let delay = Duration::from_millis(123);
    assert_eq!(
        Some(saturating_await_deadline(now, delay)),
        now.checked_add(delay)
    );
    let limit = saturating_await_deadline(now, Duration::MAX);
    assert!(limit > now);
    assert!(limit.checked_add(Duration::from_nanos(1)).is_none());
}

#[test]
fn oversized_finite_wait_stays_pending_after_idle_tick() -> TestCaseResult {
    let wait = StepIdx::new(1);
    let finish = StepIdx::new(2);
    let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
        name: "oversized_wait".into(),
        digest: WorkflowDigest::from_bytes([4; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: Box::from([
            node(
                StepIdx::ZERO,
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(SlotIdx::ZERO),
                Some(wait),
            ),
            node(
                wait,
                CompiledNodeKind::WaitUntil {
                    deadline_slot: SlotIdx::ZERO,
                },
                None,
                Some(finish),
            ),
            node(
                finish,
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            ),
        ]),
        constants: Box::from([ConstValue::F64(FiniteF64::new(f64::MAX)?)]),
        slot_count: 1,
        entry: StepIdx::ZERO,
        symbols_count: 0,
        expressions: Box::default(),
        accessors: Box::default(),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::default(),
        step_names: Box::default(),
    })?;
    let mut shard = Shard::new(ShardConfig {
        policy: vb_core::RuntimePolicy::Relaxed,
        max_active_runs: 2,
        ..ShardConfig::default()
    })?;
    let run = RunId::new(84_117);
    shard.enqueue(ShardCommand::SubmitWithContracts {
        run,
        workflow,
        caps: test_fixtures::contract_capability_for(ActionId::new(0)),
        action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
    })?;
    let now = monotonic_now();
    with_test_time(now, Some(1_000), || {
        prop_assert!(shard.tick()?);
        let timer = shard
            .pending_timer_get(run)
            .ok_or_else(|| TestCaseError::fail("missing pending wait"))?;
        prop_assert_eq!(timer.step, wait);
        prop_assert!(timer.deadline > now);
        prop_assert!(shard.tick()?);
        prop_assert_eq!(shard.pending_timer_get(run), Some(timer));
        prop_assert_eq!(shard.counters().snapshot().runs_completed, 0);
        Ok(())
    })
}
