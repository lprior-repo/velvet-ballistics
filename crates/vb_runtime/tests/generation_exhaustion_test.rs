#![forbid(unsafe_code)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::get_first,
    clippy::indexing_slicing
)]

use vb_core::ids::RunId;
use vb_runtime::shard::types::{Shard, ShardConfig};

fn run(id: u64) -> RunId {
    RunId::new(id)
}

#[test]
fn next_pending_timer_generation_returns_one_for_new_run() -> proptest::test_runner::TestCaseResult
{
    let shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.next_pending_timer_generation(run(1)), Some(1));
    Ok(())
}

#[test]
fn next_pending_timer_generation_returns_one_for_different_new_runs()
-> proptest::test_runner::TestCaseResult {
    let shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.next_pending_timer_generation(run(42)), Some(1));
    proptest::prop_assert_eq!(shard.next_pending_timer_generation(run(99)), Some(1));
    proptest::prop_assert_eq!(shard.next_pending_timer_generation(run(7)), Some(1));
    Ok(())
}

#[test]
fn next_pending_timer_generation_always_starts_at_one_for_new_runs()
-> proptest::test_runner::TestCaseResult {
    let shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.next_pending_timer_generation(run(1)), Some(1));
    proptest::prop_assert_eq!(shard.next_pending_timer_generation(run(1)), Some(1));
    Ok(())
}

#[test]
fn next_pending_timer_generation_returns_one_for_run_zero() -> proptest::test_runner::TestCaseResult
{
    let shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.next_pending_timer_generation(run(0)), Some(1));
    Ok(())
}

#[test]
fn next_pending_timer_generation_is_pure_query_no_mutation() -> proptest::test_runner::TestCaseResult
{
    let shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.next_pending_timer_generation(run(1)), Some(1));
    proptest::prop_assert_eq!(shard.next_pending_timer_generation(run(1)), Some(1));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    Ok(())
}

#[test]
fn next_pending_timer_generation_is_independent_of_other_runs()
-> proptest::test_runner::TestCaseResult {
    let shard = Shard::new(ShardConfig::default())?;
    for i in 0..100u64 {
        proptest::prop_assert_eq!(shard.next_pending_timer_generation(run(i)), Some(1));
    }
    Ok(())
}

#[test]
fn next_pending_timer_generation_handles_max_run_id() -> proptest::test_runner::TestCaseResult {
    let shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.next_pending_timer_generation(run(u64::MAX)), Some(1));
    Ok(())
}

#[test]
fn shard_new_has_no_pending_timers_and_returns_generation_one()
-> proptest::test_runner::TestCaseResult {
    let shard = Shard::new(ShardConfig::default())?;
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.next_pending_timer_generation(run(1)), Some(1));
    Ok(())
}

#[test]
fn shard_new_with_custom_config_returns_generation_one() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 64,
        trace_capacity: 128,
        step_budget_per_tick: 100,
        max_active_runs: 16,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Strict,
    };
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.next_pending_timer_generation(run(1)), Some(1));
    Ok(())
}
