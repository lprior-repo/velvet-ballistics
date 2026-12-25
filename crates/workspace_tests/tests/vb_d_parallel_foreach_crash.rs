use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use std::{num::NonZeroUsize, sync::Arc};
use vb_core::{CapabilitySet, RunId, RuntimePolicy};
use vb_runtime::{journal::StorageRuntimeJournal, runtime::Runtime, shard::ShardConfig};
use vb_storage::{FjallJournal, JournalEvent};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const RUN: RunId = RunId::new(7_731);

// Item 2 (value 0) fails inside a parallel lane and its handler recovers it. The run is
// killed right after that failure is journaled, while the second item is still open.
const SOURCE: &str = "version: velvet-ballistics/v1
name: parallel_handled_crash
when: {manual: {}}
vars: {xs: [1, 0, 2]}
steps:
  - id: loop
    for_each:
      variable: entry
      input: $vars.xs
      at_once: 2
      steps:
        - id: projected
          set: {output: projected_value, value: '10 / $entry'}
          on_error: {handler: tail}
        - id: tail
          if: 'false'
          set: {output: recovered, value: '7'}
  - id: counted
    set: {output: counted, value: 'count($step.loop)'}
  - id: done
    finish: {result: '$counted'}
";

fn open(journal: Arc<FjallJournal>) -> TestResult<Runtime> {
    Ok(Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Journaled,
            step_budget_per_tick: 1,
            ..ShardConfig::default()
        },
        StorageRuntimeJournal::shared_strict(journal),
    )?)
}

fn step_failures(events: &[JournalEvent]) -> usize {
    events
        .iter()
        .filter(|event| matches!(event, JournalEvent::StepFailed { .. }))
        .count()
}

fn finished(events: &[JournalEvent]) -> usize {
    events
        .iter()
        .filter(|event| matches!(event, JournalEvent::RunFinished { .. }))
        .count()
}

#[test]
fn crash_after_second_item_failure_resumes_and_completes_like_serial() -> TestResult {
    let workflow = vb_compile::compile_workflow(SOURCE.as_bytes())?;
    let directory = tempfile::tempdir()?;
    {
        let journal = Arc::new(FjallJournal::open(directory.path(), None)?);
        vb_storage::submit_artifact_with_contracts(
            &journal,
            &workflow,
            RuntimePolicy::Journaled,
            &[],
        )?;
        let mut runtime = open(journal.clone())?;
        runtime.submit_direct_with_grants_and_contracts(
            RUN,
            workflow.clone(),
            CapabilitySet::empty(),
            Box::new([]),
        )?;
        let mut crashed = false;
        for _ in 0..512 {
            runtime.tick_all()?;
            if step_failures(&journal.events_for_run_full(RUN)?) >= 1 {
                crashed = true;
                break;
            }
        }
        ensure!(crashed, "the handled failure was never journaled")?;
        try_assert_eq!(finished(&journal.events_for_run_full(RUN)?), 0)?;
    }
    let journal = Arc::new(FjallJournal::open(directory.path(), None)?);
    let mut runtime = open(journal.clone())?;
    runtime
        .recover_and_resume(RUN)
        .map_err(|error| format!("recover: {error:?}"))?;
    for _ in 0..512 {
        runtime.tick_all()?;
        if runtime.counters_snapshot().runs_completed == 1 {
            break;
        }
    }
    try_assert_eq!(runtime.counters_snapshot().runs_failed, 0)?;
    try_assert_eq!(runtime.counters_snapshot().runs_completed, 1)?;
    try_assert_eq!(step_failures(&journal.events_for_run_full(RUN)?), 1)?;
    try_assert_eq!(finished(&journal.events_for_run_full(RUN)?), 1)?;
    Ok(())
}
