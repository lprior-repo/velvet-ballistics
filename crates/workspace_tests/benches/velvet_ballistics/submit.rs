use super::{
    SMALL_WORKFLOW, WallBencher, assert_latency_within_budget, bench_latency_budget_us, metadata,
    report_latency_budget_success,
};
use criterion::Criterion;
use std::hint::black_box;
use std::num::NonZeroUsize;
use std::time::{Duration, Instant};
use vb_core::{CapabilitySet, CompiledWorkflow, RunId, RuntimePolicy, StepIdx};
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::{Shard, ShardCommand, ShardConfig};
use vb_runtime::trace::TraceEvent;

const MAX_DRIVE_TICKS: usize = 64;

struct ShardFixture {
    shard: Shard,
    command: Option<ShardCommand>,
}

struct DirectFixture {
    runtime: Runtime,
    workflow: Option<CompiledWorkflow>,
}

fn bench_run() -> RunId {
    RunId::new(1)
}

fn submit_config() -> ShardConfig {
    ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 1,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    }
}

fn exit_failed(benchmark: &str) -> ! {
    eprintln!("benchmark operation failed: benchmark={benchmark}");
    std::process::exit(1)
}

fn shard_fixture(workflow: Option<&CompiledWorkflow>) -> Option<ShardFixture> {
    let workflow = workflow?;
    let shard = Shard::new(submit_config()).ok()?;
    Some(ShardFixture {
        shard,
        command: Some(ShardCommand::Submit {
            run: bench_run(),
            workflow: workflow.clone(),
            caps: CapabilitySet::empty(),
        }),
    })
}

fn direct_fixture(workflow: Option<&CompiledWorkflow>) -> Option<DirectFixture> {
    let workflow = workflow?;
    let shard_count = NonZeroUsize::new(1)?;
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, submit_config()).ok()?;
    Some(DirectFixture {
        runtime,
        workflow: Some(workflow.clone()),
    })
}

fn drive_until<T>(
    target: &mut T,
    mut tick: impl FnMut(&mut T) -> bool,
    done: impl Fn(&T) -> bool,
) -> bool {
    for _ in 0..MAX_DRIVE_TICKS {
        if !tick(target) {
            return false;
        }
        if done(target) {
            return true;
        }
    }
    false
}

fn shard_submit_to_start(fixture: &mut ShardFixture) -> bool {
    let Some(command) = fixture.command.take() else {
        return false;
    };
    fixture.shard.enqueue(command).is_ok()
        && drive_until(
            fixture,
            |f| matches!(f.shard.tick(), Ok(true)),
            |f| f.shard.counters().snapshot().steps_executed > 0,
        )
}

fn shard_submit_to_finish(fixture: &mut ShardFixture) -> bool {
    let Some(command) = fixture.command.take() else {
        return false;
    };
    fixture.shard.enqueue(command).is_ok()
        && drive_until(
            fixture,
            |f| matches!(f.shard.tick(), Ok(true)),
            |f| f.shard.counters().snapshot().runs_completed > 0,
        )
}

fn direct_submit_to_finish(fixture: &mut DirectFixture) -> bool {
    let Some(workflow) = fixture.workflow.take() else {
        return false;
    };
    fixture.runtime.submit_direct(bench_run(), workflow).is_ok()
        && drive_until(
            fixture,
            |f| matches!(f.runtime.tick_all(), Ok(true)),
            |f| f.runtime.counters_snapshot().runs_completed > 0,
        )
}

fn shard_started(fixture: &ShardFixture) -> bool {
    let run = bench_run();
    let ring = fixture.shard.trace_ring();
    ring.snapshot_for_run(run, ring.capacity())
        .contains(&TraceEvent::StepStarted {
            run,
            step: StepIdx::new(0),
        })
}

fn shard_finished(fixture: &ShardFixture) -> bool {
    let run = bench_run();
    let counters = fixture.shard.counters().snapshot();
    let ring = fixture.shard.trace_ring();
    counters.runs_completed == 1
        && counters.runs_failed == 0
        && ring
            .snapshot_for_run(run, ring.capacity())
            .contains(&TraceEvent::RunFinished { run })
}

fn direct_finished(fixture: &DirectFixture) -> bool {
    let run = bench_run();
    let counters = fixture.runtime.counters_snapshot();
    counters.runs_completed == 1
        && counters.runs_failed == 0
        && fixture
            .runtime
            .list_events(run)
            .is_ok_and(|events| events.contains(&TraceEvent::RunFinished { run }))
}

fn timed_submit<T, S, M, V>(
    bencher: &mut WallBencher<'_>,
    benchmark: &str,
    mut setup: S,
    mut submit: M,
    mut verify: V,
) where
    S: FnMut() -> Option<T>,
    M: FnMut(&mut T) -> bool,
    V: FnMut(&T) -> bool,
{
    bencher.iter_custom(|iterations| {
        let budget_us = bench_latency_budget_us();
        let mut total = Duration::ZERO;
        let mut max_elapsed = Duration::ZERO;
        for _ in 0..iterations {
            let Some(mut fixture) = setup() else {
                exit_failed(benchmark)
            };
            let start = Instant::now();
            let submitted = submit(black_box(&mut fixture));
            let elapsed = start.elapsed();
            if !(black_box(submitted) && verify(&fixture)) {
                exit_failed(benchmark);
            }
            assert_latency_within_budget(benchmark, elapsed, budget_us);
            total = total.saturating_add(elapsed);
            max_elapsed = max_elapsed.max(elapsed);
        }
        report_latency_budget_success(benchmark, max_elapsed, budget_us);
        total
    });
}

pub(super) fn benches(c: &mut Criterion) {
    let workflow = vb_compile::compile_workflow(SMALL_WORKFLOW).ok();
    let mut group = c.benchmark_group("submit_latency");

    group.bench_function(
        metadata(
            "shard_submit_to_start",
            SMALL_WORKFLOW,
            "fixture=small_workflow;surface=shard_submit;phase=start;policy=relaxed",
        ),
        |b| {
            timed_submit(
                b,
                "shard_submit_to_start",
                || shard_fixture(workflow.as_ref()),
                shard_submit_to_start,
                shard_started,
            )
        },
    );

    group.bench_function(
        metadata(
            "shard_submit_to_finish",
            SMALL_WORKFLOW,
            "fixture=small_workflow;surface=shard_submit;phase=finish;policy=relaxed",
        ),
        |b| {
            timed_submit(
                b,
                "shard_submit_to_finish",
                || shard_fixture(workflow.as_ref()),
                shard_submit_to_finish,
                shard_finished,
            )
        },
    );

    group.bench_function(
        metadata(
            "direct_api_submit_to_finish",
            SMALL_WORKFLOW,
            "fixture=small_workflow;surface=direct_api_submit;phase=finish;policy=relaxed;shards=1",
        ),
        |b| {
            timed_submit(
                b,
                "direct_api_submit_to_finish",
                || direct_fixture(workflow.as_ref()),
                direct_submit_to_finish,
                direct_finished,
            )
        },
    );

    group.finish();
}
