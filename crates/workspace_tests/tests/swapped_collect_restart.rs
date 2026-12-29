#![forbid(unsafe_code)]

use std::{process::Command, sync::Arc};
use vb_core::{
    CapabilitySet, CompiledWorkflow, RunId, RuntimePolicy::Strict, SlotValue, StepBudget,
    ValueStore,
};
use vb_runtime::admission::{AcceptedArtifactStore, StorageArtifactStore};
use vb_runtime::engine::{
    EvidenceCollector, RetryPolicy, RuntimeEngineError, RuntimeSignal, drive_deterministic_full,
};
use vb_runtime::primitives::collect::CollectStates;
use vb_storage::FjallJournal;
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq, try_assert_ne};

type ResultOf<T = ()> = Result<T, Box<dyn std::error::Error>>;
const CHILD_DB: &str = "VB_SWAPPED_COLLECT_RESTART_DB";
const STORED: i32 = 73;

fn compile(first: &str, second: &str) -> ResultOf<CompiledWorkflow> {
    let yaml = format!(
        r#"version: velvet-ballistics/v1
name: swapped_collect
when: {{manual: {{}}}}
inputs:
  {first}: {{is: list, of: number, max: 5}}
  {second}: {{is: list, of: number, max: 5}}
steps:
  - id: gathered
    collect:
      source: '$input.alpha'
      variable: batch
      pages: 3
      steps:
        - id: copy
          set: {{output: copied, value: '$batch'}}
  - id: done
    finish: {{result: '$step.gathered'}}
"#
    );
    Ok(vb_compile::compile_workflow(yaml.as_bytes())?)
}

#[test]
fn swapped_inputs_survive_strict_process_restart() -> ResultOf {
    let first = compile("alpha", "beta")?;
    let swapped = compile("beta", "alpha")?;
    if let Some(path) = std::env::var_os(CHILD_DB) {
        let journal = FjallJournal::open(path, None)?;
        for plan in [&first, &swapped] {
            vb_storage::submit_artifact(&journal, plan, Strict)?;
        }
        // Stop without closing the journal or running Rust destructors.
        std::process::exit(STORED);
    }
    try_assert_ne!(first.digest(), swapped.digest())?;
    try_assert_ne!(
        first.semantic_source_identity().ok_or("identity")?,
        swapped
            .semantic_source_identity()
            .ok_or("swapped identity")?
    )?;
    let dir = tempfile::tempdir()?;
    let child = Command::new(std::env::current_exe()?)
        .args(["--exact", "swapped_inputs_survive_strict_process_restart"])
        .env(CHILD_DB, dir.path())
        .output()?;
    ensure!(child.status.code() == Some(STORED), "writer: {child:?}")?;
    let store = StorageArtifactStore::new(Arc::new(FjallJournal::open(dir.path(), None)?));
    check_reload(&store, &first, 0)?;
    check_reload(&store, &swapped, 1)
}

fn check_reload(
    store: &StorageArtifactStore,
    original: &CompiledWorkflow,
    alpha: usize,
) -> ResultOf {
    let artifact = store.load_accepted_artifact(original.digest())?;
    let restored = vb_storage::admission::verify_accepted_artifact_for_policy(&artifact, Strict)?;
    try_assert_eq!(&restored, original)?;
    for plan in [original, &restored] {
        for short in 0..=1 {
            execute(plan, short, alpha == short)?;
        }
    }
    Ok(())
}

fn execute(plan: &CompiledWorkflow, short: usize, fits: bool) -> ResultOf {
    let mut frame = vb_core::new_run_frame(RunId::new(137), plan)?;
    let mut store = ValueStore::new();
    let values = [SlotValue::I64(7), SlotValue::I64(4), SlotValue::I64(9)];
    for (index, input) in plan.input_slots().iter().enumerate() {
        let list = if index == short {
            values.to_vec()
        } else {
            vec![SlotValue::I64(13); 5]
        };
        frame.write_slot(input.slot, SlotValue::List(store.insert_list(list)?))?;
    }
    check_signal(drive(plan, &mut frame, &mut store), fits, &store, &values)
}

fn drive(
    plan: &CompiledWorkflow,
    frame: &mut vb_core::RunFrame,
    store: &mut ValueStore,
) -> Result<RuntimeSignal, RuntimeEngineError> {
    drive_deterministic_full(
        plan,
        frame,
        &mut StepBudget::new(64),
        store,
        &[],
        RetryPolicy::NEVER,
        &mut EvidenceCollector::new(),
        &mut CollectStates::new(),
        &CapabilitySet::empty(),
        1,
    )
}

fn check_signal(
    signal: Result<RuntimeSignal, RuntimeEngineError>,
    fits: bool,
    store: &ValueStore,
    values: &[SlotValue],
) -> ResultOf {
    match (fits, signal) {
        (true, Ok(RuntimeSignal::Finished(SlotValue::List(id)))) => {
            try_assert_eq!(store.list(id)?, values)?
        }
        (false, Err(RuntimeEngineError::Core(vb_core::EngineError::CollectItemLimitExceeded))) => {}
        other => return Err(format!("wrong positional input after restart: {other:?}").into()),
    }
    Ok(())
}
