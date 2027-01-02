//! A Flow file runs to its end on the same runtime and journal as a YAML workflow.
#![forbid(unsafe_code)]
#![cfg(not(miri))]

#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;
#[path = "support/journal_guard.rs"]
mod journal_guard;

use serde_json::{Value, json};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;
use vb_compile::flow::{FlowPlan, compile_flow};
use vb_core::{RunId, RuntimePolicy};
use vb_runtime::journal::StorageRuntimeJournal;
use vb_runtime::runtime::{ResultValue, Runtime};
use vb_runtime::shard::ShardConfig;
use vb_storage::{FjallJournal, JournalEvent};

type Tested<T = ()> = Result<T, Box<dyn std::error::Error>>;

struct Case {
    dir: tempfile::TempDir,
    source: String,
    contract: Value,
}

fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/flow")
        .join(name)
}

impl Case {
    fn new(name: &str) -> Tested<Self> {
        let contract = std::fs::read_to_string(example(&format!("{name}.json")))?;
        Ok(Self {
            dir: tempfile::tempdir()?,
            source: std::fs::read_to_string(example(&format!("{name}.vl")))?,
            contract: serde_json::from_str(&contract)?,
        })
    }

    /// Change the source and approve the changed bytes.
    fn edit(mut self, from: &str, to: &str) -> Self {
        self.source = self.source.replacen(from, to, 1);
        self.approve()
    }

    fn approve(mut self) -> Self {
        if let Some(approved) = self.contract.get_mut("approved") {
            *approved = Value::String(self.source.clone());
        }
        self
    }

    fn db(&self) -> PathBuf {
        self.dir.path().join("journal")
    }

    fn run(&self, input: &str) -> Tested<Output> {
        let path = |name: &str| self.dir.path().join(name);
        std::fs::write(path("flow.vl"), &self.source)?;
        std::fs::write(path("flow.json"), self.contract.to_string())?;
        std::fs::write(path("input.json"), input)?;
        Ok(cli()
            .arg("run-flow")
            .arg(path("flow.vl"))
            .arg("--contract")
            .arg(path("flow.json"))
            .arg("--input")
            .arg(path("input.json"))
            .arg("--db")
            .arg(self.db())
            .args(["--emit", "yaml"])
            .output()?)
    }

    fn result(&self, input: &Value) -> Tested<Value> {
        let output = self.run(&input.to_string())?;
        if !output.status.success() {
            return Err(said(&output).into());
        }
        Ok(serde_saphyr::from_str(&String::from_utf8(output.stdout)?)?)
    }

    fn refused(&self, input: &str) -> Tested<(Option<i32>, String)> {
        let output = self.run(input)?;
        Ok((output.status.code(), said(&output)))
    }

    fn plan(&self) -> Tested<FlowPlan> {
        Ok(compile_flow(&self.source, &self.contract.to_string())?)
    }

    fn journal_command(&self, args: &[&str]) -> Tested<Output> {
        Ok(cli().args(args).arg("--db").arg(self.db()).output()?)
    }
}

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
}

fn said(output: &Output) -> String {
    [&output.stdout, &output.stderr]
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .concat()
}

fn field<'a>(report: &'a Value, name: &str) -> Option<&'a Value> {
    report.get(name)
}

fn run_id(report: &Value, name: &str) -> Tested<u64> {
    let run = field(report, name).and_then(Value::as_u64);
    Ok(run.ok_or("the report names no run")?)
}

fn triage_input() -> Value {
    json!({"blocked": false, "owner": "sam", "score": 95, "tries": 2})
}

#[test]
fn a_flow_runs_from_file_to_result() -> Tested {
    let _guard = journal_guard::acquire()?;
    let case = Case::new("triage")?;
    for (input, expected) in [
        (
            triage_input(),
            json!({"label": "ship", "owner": "sam", "points": 85}),
        ),
        (
            json!({"blocked": true, "owner": "sam", "score": 95, "tries": 0}),
            json!({"label": "hold", "owner": "sam", "points": 95}),
        ),
        (
            json!({"blocked": false, "owner": "al", "score": 84, "tries": 1}),
            json!({"label": "hold", "owner": "al", "points": 79}),
        ),
    ] {
        let report = case.result(&input)?;
        check_assert_eq!(field(&report, "result"), Some(&expected), "{input}");
        check_assert_eq!(field(&report, "status"), Some(&json!("completed")));
    }
    Ok(())
}

#[test]
fn division_is_euclidean_and_its_guard_is_taken() -> Tested {
    let _guard = journal_guard::acquire()?;
    let case = Case::new("ratio")?;
    for (value, by, quotient, rest) in [
        (-7_i64, 3_i64, -3, 2),
        (7, 3, 2, 1),
        (-6, 3, -2, 0),
        (-1, 10, -1, 9),
        (-7, 0, 0, 0),
    ] {
        let report = case.result(&json!({"by": by, "value": value}))?;
        let expected = json!({"quotient": quotient, "rest": rest});
        check_assert_eq!(field(&report, "result"), Some(&expected), "{value} by {by}");
    }
    Ok(())
}

#[test]
fn what_cannot_run_is_refused_before_anything_is_stored() -> Tested {
    let _guard = journal_guard::acquire()?;
    let ratio = || Case::new("ratio");
    let input = r#"{"by":3,"value":-7}"#;
    let mut foreign = ratio()?;
    foreign.contract = Case::new("triage")?.contract;
    let unguarded = ratio()?.edit("in.by<=0", "in.by<=-5");
    let lazy = ratio()?.edit(
        "cond=(in.by<=0)",
        "cond=(in.by<=0||(in.by!=0&&in.value/in.by>200))",
    );
    let lazy = lazy.edit("uses=[in.by]", "uses=[in.by,in.value]");
    let wait = ratio()?.edit(
        "node split",
        "node rest kind=wait uses=[] sets=[]\n  wait dur=1 next=split\nnode split",
    );
    let wait = wait.edit("set=[] next=split", "set=[] next=rest");
    for (case, input, code, reason) in [
        (foreign, input, 3, "E_POLICY"),
        (unguarded, input, 3, "E_DIV_ZERO"),
        (lazy, input, 3, "E_DIV_ZERO"),
        (wait, input, 3, "wait"),
        (ratio()?, r#"{"by":11,"value":-7}"#, 2, "in.by"),
        (ratio()?, r#"{"by":3}"#, 2, "in"),
        (ratio()?, "{", 2, "input"),
    ] {
        let (actual, message) = case.refused(input)?;
        check_assert_eq!(actual, Some(code), "{message}");
        check_condition!(message.contains(reason), "{reason}: {message}");
        check_condition!(!case.db().exists(), "{reason} left a journal");
    }
    Ok(())
}

fn limit(journal: &FjallJournal, run: RunId) -> Tested<Option<u64>> {
    let events = journal.events_for_run_full(run)?;
    Ok(events.iter().find_map(|event| match event {
        JournalEvent::RunAdmissionBudget { budget, .. } => Some(budget.max_run_time_seconds),
        _ => None,
    }))
}

#[test]
fn the_journal_replays_a_flow_and_starts_it_over() -> Tested {
    let _guard = journal_guard::acquire()?;
    let case = Case::new("triage")?;
    let first = run_id(&case.result(&triage_input())?, "run_id")?;
    let replayed = case.journal_command(&["replay", &first.to_string()])?;
    check_condition!(replayed.status.success(), "{}", said(&replayed));
    check_condition!(said(&replayed).contains("terminal: RunFinished"));

    let second = start_over(&case, first)?;
    let journal = FjallJournal::open(case.db(), None)?;
    check_assert_eq!(limit(&journal, RunId::new(first))?, Some(5));
    check_assert_eq!(limit(&journal, second)?, Some(5));
    Ok(())
}

fn start_over(case: &Case, run: u64) -> Tested<RunId> {
    let run = run.to_string();
    let output = case.journal_command(&["retry", &run, "--from-start", "--emit", "yaml"])?;
    if !output.status.success() {
        return Err(said(&output).into());
    }
    let report: Value = serde_saphyr::from_str(&String::from_utf8(output.stdout)?)?;
    Ok(RunId::new(run_id(&report, "run_id")?))
}

/// One step in each tick, so that a runtime can stop between any two steps.
fn single_step(db: &Path) -> Tested<Runtime> {
    let journal = Arc::new(FjallJournal::open(db, None)?);
    let config = ShardConfig {
        policy: RuntimePolicy::Strict,
        step_budget_per_tick: 1,
        ..ShardConfig::default()
    };
    let journal = StorageRuntimeJournal::shared_strict(journal);
    Ok(Runtime::new(NonZeroUsize::MIN, config, journal)?)
}

/// Recover `run` and take at most `ticks` steps. The result is there if it finished.
fn recovered(case: &Case, run: RunId, ticks: usize) -> Tested<Option<String>> {
    let mut runtime = single_step(&case.db())?;
    runtime.watch_result(run)?;
    runtime.recover_stored_run(run)?;
    for _ in 0..ticks {
        runtime.tick_all()?;
    }
    match runtime.take_result(run)?.map(|finished| finished.value) {
        Some(ResultValue::Clean { value, store }) => {
            Ok(Some(case.plan()?.result(value, &store)?.to_string()))
        }
        Some(other) => Err(format!("{other:?}").into()),
        None => Ok(None),
    }
}

#[test]
fn a_flow_stopped_between_two_steps_goes_on_from_the_journal() -> Tested {
    let _guard = journal_guard::acquire()?;
    let case = Case::new("triage")?;
    let first = run_id(&case.result(&triage_input())?, "run_id")?;
    for stop in 1..8 {
        let run = start_over(&case, first)?;
        check_assert_eq!(recovered(&case, run, stop)?, None, "stopped after {stop}");
        let before = FjallJournal::open(case.db(), None)?
            .events_for_run_full(run)?
            .len();
        check_condition!(before > 4, "{stop} ticks wrote {before} events");
        let result = recovered(&case, run, 20)?;
        let expected = r#"{"label":"ship","owner":"sam","points":85}"#;
        check_assert_eq!(result.as_deref(), Some(expected), "stopped after {stop}");
    }
    Ok(())
}

#[test]
fn a_run_past_its_deadline_does_not_finish() -> Tested {
    let _guard = journal_guard::acquire()?;
    let case = Case::new("triage")?.edit("to=5s", "to=2s");
    check_assert_eq!(case.plan()?.deadline().get(), 2);
    let first = run_id(&case.result(&triage_input())?, "run_id")?;
    let running = start_over(&case, first)?;
    let stored = start_over(&case, first)?;
    let mut runtime = single_step(&case.db())?;
    runtime.watch_result(running)?;
    runtime.recover_stored_run(running)?;
    runtime.tick_all()?;
    check_condition!(runtime.take_result(running)?.is_none());
    check_condition!(
        runtime.watch_result(stored).is_err(),
        "a shard keeps one watch while its run is active"
    );
    std::thread::sleep(std::time::Duration::from_millis(2100));
    for _ in 0..20 {
        runtime.tick_all()?;
    }
    let counters = runtime.counters_snapshot();
    check_assert_eq!((counters.runs_completed, counters.runs_failed), (0, 1));
    check_condition!(runtime.take_result(running)?.is_none());
    check_condition!(
        runtime.watch_result(stored).is_ok(),
        "a failed run frees it"
    );
    let late = runtime
        .recover_stored_run(stored)
        .map_err(|e| e.to_string());
    check_condition!(
        late.as_ref()
            .is_err_and(|reason| reason.contains("run_lifetime_expired")),
        "{late:?}"
    );
    Ok(())
}
