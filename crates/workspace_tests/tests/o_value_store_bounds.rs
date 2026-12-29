#![forbid(unsafe_code)]
//! A run's values are bounded while it runs by the limits recovery applies, and a run that passes one fails alone.
use std::{num::NonZeroUsize, sync::Arc};
use vb_core::{CompiledWorkflow, RunId, RuntimePolicy, ValueStore, root_bundle::OwnedRootBundle};
use vb_runtime::{journal::StorageRuntimeJournal, runtime::Runtime, shard::ShardConfig};
use vb_storage::FjallJournal;
use velvet_ballistics_workspace_tests::try_assert_eq;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const HEAD: &str = "version: velvet-ballistics/v1\nname: o_bounds\nwhen: {manual: {}}\n";
const PARK: &str = "  - id: clock\n    set: {output: duration, value: '3600'}\n  - id: pause\n    wait: {timeout: '$step.clock'}\n  - id: done\n    finish: {result: '$step.clock'}\n";

fn compile(yaml: &str) -> TestResult<CompiledWorkflow> {
    vb_compile::compile_workflow(yaml.as_bytes()).map_err(|error| {
        let text = format!("{error}").chars().take(400).collect::<String>();
        text.into()
    })
}

fn open(journal: Arc<FjallJournal>) -> TestResult<Runtime> {
    let config = ShardConfig {
        policy: RuntimePolicy::Strict,
        ..ShardConfig::default()
    };
    let journal = StorageRuntimeJournal::shared_strict(journal);
    Ok(Runtime::new(NonZeroUsize::MIN, config, journal)?)
}

/// Commit and activate a run whose list input takes its default value.
fn activate(
    journal: &Arc<FjallJournal>,
    runtime: &mut Runtime,
    run: RunId,
    yaml: &str,
) -> TestResult {
    let workflow = compile(yaml)?;
    let mut store = ValueStore::with_max_slots(workflow.resource_contract().max_slots);
    if let Some(metadata) = workflow.source_metadata() {
        vb_core::workflow::source_metadata::seed_source_symbols(metadata, &mut store)?;
    }
    let bundle = OwnedRootBundle::new(Box::default(), store.checkpoint_v1(), &workflow)?;
    let artifact =
        vb_storage::admission::prepare_compiled_artifact(&workflow, RuntimePolicy::Strict, &[])?;
    let digest = vb_core::WorkflowDigest::from_bytes(blake3::hash(yaml.as_bytes()).into());
    let source = vb_storage::WorkflowSourceRecord {
        digest,
        source: yaml.as_bytes().to_vec(),
    };
    let record =
        vb_storage::OwnedRunInputsRecordV1::new(run, artifact.digest, digest, &bundle, &workflow)?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    let header = vb_storage::RunHeaderRecord {
        run,
        workflow_id: vb_core::WorkflowId::new(0),
        compiled_digest: workflow.digest(),
        status: 0,
        accepted_at_ms: u64::try_from(now.as_millis())?,
    };
    let submission = vb_storage::RunSubmission::owned(source, artifact, record, header)?;
    journal.commit_run_submission(&submission, RuntimePolicy::Strict)?;
    Ok(runtime.activate_owned_submission(run, digest)?)
}

/// (runs failed, runs completed, live runs) before a restart, and the live runs after it.
fn outcome(runtime: &Runtime) -> (u64, u64, usize) {
    let counters = runtime.counters_snapshot();
    (
        counters.runs_failed,
        counters.runs_completed,
        runtime.list_active_runs(8, None).len(),
    )
}

fn nested(depth: usize) -> String {
    let mut yaml = format!(
        "{HEAD}vars: {{xs: [3, 5]}}\nsteps:\n  - id: s0\n    set: {{output: v0, value: 'append($vars.xs, 1)'}}\n"
    );
    for (previous, step) in (1..depth).enumerate() {
        yaml.push_str(&format!("  - id: s{step}\n    set: {{output: v{step}, value: 'append($vars.xs, $step.s{previous})'}}\n"));
    }
    yaml.push_str(PARK);
    yaml
}

fn numbers(count: usize) -> String {
    (0..count)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

fn copies(items: usize, steps: usize, appends: usize) -> String {
    let mut yaml = format!(
        "{HEAD}inputs:\n  items: {{is: list, of: number, max: 65535, default: [{}]}}\nsteps:\n",
        numbers(items)
    );
    for step in 0..steps {
        let value = (0..appends).fold(String::from("$input.items"), |inner, _| {
            format!("append({inner}, 1)")
        });
        yaml.push_str(&format!(
            "  - id: s{step}\n    set: {{output: v{step}, value: '{value}'}}\n"
        ));
    }
    yaml.push_str(PARK);
    yaml
}

/// Run `yaml` until it rests, then restart. A run that parks must come back.
fn live_then_restart(yaml: &str, live: (u64, u64, usize)) -> TestResult {
    let dir = tempfile::tempdir()?;
    let run = RunId::new(9_001);
    {
        let journal = Arc::new(FjallJournal::open(dir.path(), None)?);
        let mut runtime = open(journal.clone())?;
        activate(&journal, &mut runtime, run, yaml)?;
        for _ in 0..40 {
            runtime.tick_all()?;
        }
        try_assert_eq!(outcome(&runtime), live, "live")?;
        if live.0 == 1 {
            let healthy = RunId::new(9_002);
            activate(&journal, &mut runtime, healthy, &nested(3))?;
            runtime.tick_all()?;
            try_assert_eq!(outcome(&runtime), (1, 0, 1), "another run is not affected")?;
        }
    }
    if live.2 == 1 {
        let journal = Arc::new(FjallJournal::open(dir.path(), None)?);
        let mut runtime = open(journal)?;
        runtime.recover_and_resume(run)?;
        try_assert_eq!(runtime.tick_all().map(|_| ()), Ok(()))?;
        try_assert_eq!(outcome(&runtime), (0, 0, 1), "after restart")?;
    }
    Ok(())
}

#[test]
fn a_list_nested_to_the_limit_parks_and_recovers() -> TestResult {
    live_then_restart(&nested(63), (0, 0, 1))
}

#[test]
fn a_list_nested_past_the_limit_fails_its_run_before_it_parks() -> TestResult {
    live_then_restart(&nested(70), (1, 0, 0))
}

#[test]
fn a_run_that_copies_past_its_bound_fails_alone() -> TestResult {
    live_then_restart(&copies(9_900, 19, 50), (1, 0, 0))
}

#[test]
fn a_run_under_its_bound_parks_and_recovers() -> TestResult {
    live_then_restart(&copies(9_900, 1, 50), (0, 0, 1))
}

#[test]
fn a_serial_for_each_finishes_at_its_declared_maximum() -> TestResult {
    let yaml = format!(
        "{HEAD}inputs:\n  nums: {{is: list, of: number, max: 1000, default: [{}]}}\nsteps:\n  - id: loop\n    for_each:\n      variable: entry\n      input: '$input.nums'\n      steps:\n        - id: add\n          set: {{output: next, value: '$entry + 1'}}\n  - id: done\n    finish: {{result: '$steps.loop'}}\n",
        numbers(1_000)
    );
    live_then_restart(&yaml, (0, 1, 0))
}
