//! Run a checked Flow file to its end on the runtime, with a strict journal.
//!
//! The source, the plan and the input are durable before the first step starts. The
//! plan digest covers the host contract.
use crate::app_impl::prelude::*;
use std::path::Path;
use vb_compile::flow::{FlowError, FlowPlan, FlowValue, compile_flow};
use vb_core::{RunId, RuntimePolicy, WorkflowDigest};
use vb_runtime::runtime::{ResultValue, Runtime};
use vb_storage::{FjallJournal, OwnedRunInputsRecordV1, RunSubmission, WorkflowSourceRecord};

struct Failure {
    message: String,
    code: CliExitCode,
}

fn failure(code: CliExitCode, message: impl ToString) -> Failure {
    Failure {
        message: message.to_string(),
        code,
    }
}

fn storage(error: impl ToString) -> Failure {
    failure(CliExitCode::StorageError, error)
}

fn runtime_failed(error: impl ToString) -> Failure {
    failure(CliExitCode::RuntimeFailed, error)
}

struct Files {
    source: String,
    contract: String,
    input: String,
}

struct Finished {
    run: RunId,
    digest: WorkflowDigest,
    result: FlowValue,
    steps: u64,
}

pub(crate) fn cmd_run_flow(
    workflow: &Path,
    contract: &Path,
    input: &Path,
    db: &Path,
    output: OutputFormat,
) -> ExitCode {
    let files = match read_files(workflow, contract, input, output) {
        Ok(files) => files,
        Err(code) => return code,
    };
    match run(&files, db) {
        Ok(finished) => report(&finished, output),
        Err(failure) => {
            write_failure_message(&failure.message, output, failure.code);
            failure.code.into()
        }
    }
}

fn read_files(
    workflow: &Path,
    contract: &Path,
    input: &Path,
    output: OutputFormat,
) -> Result<Files, ExitCode> {
    let text = |path: &Path| {
        let bytes = read_file(path, output, CliExitCode::ValidationFailed)?;
        String::from_utf8(bytes).map_err(|_| {
            let message = format!("{} is not UTF-8", path.display());
            write_failure_message(&message, output, CliExitCode::ValidationFailed);
            ExitCode::from(CliExitCode::ValidationFailed)
        })
    };
    Ok(Files {
        source: text(workflow)?,
        contract: text(contract)?,
        input: text(input)?,
    })
}

fn run(files: &Files, db: &Path) -> Result<Finished, Failure> {
    let plan = compile_flow(&files.source, &files.contract)
        .map_err(|error| failure(CliExitCode::CompileFailed, error))?;
    let run = RunId::new(crate::submit::generate_submit_run_id());
    let source = files.source.as_bytes().to_vec();
    let source = WorkflowSourceRecord {
        digest: WorkflowDigest::from_bytes(blake3::hash(&source).into()),
        source,
    };
    let source_digest = source.digest;
    let submission = submission(&plan, &files.input, run, source)?;
    let journal = Arc::new(FjallJournal::open(db, None).map_err(storage)?);
    journal
        .commit_run_submission(&submission, RuntimePolicy::Strict)
        .map_err(storage)?;
    let mut runtime = strict_runtime(journal)?;
    runtime.watch_result(run).map_err(runtime_failed)?;
    runtime
        .activate_owned_submission(run, source_digest)
        .map_err(runtime_failed)?;
    let (result, steps) = drive(&mut runtime, &plan, run)?;
    // The run is over and journaled; the report only counts what was drained.
    let _report = runtime
        .shutdown_graceful()
        .map_err(|error| runtime_failed(format!("shutdown: {error}")))?;
    Ok(Finished {
        run,
        digest: plan.workflow().digest(),
        result,
        steps,
    })
}

/// Everything that the journal must hold before the run may start.
fn submission(
    plan: &FlowPlan,
    input: &str,
    run: RunId,
    source: WorkflowSourceRecord,
) -> Result<RunSubmission, Failure> {
    let workflow = plan.workflow();
    let bundle = plan.input(input).map_err(|error| match error {
        FlowError::Input { .. } => failure(CliExitCode::ValidationFailed, error),
        other => failure(CliExitCode::CompileFailed, other),
    })?;
    let artifact =
        vb_storage::admission::prepare_compiled_artifact(workflow, RuntimePolicy::Strict, &[])
            .map_err(storage)?;
    let header = crate::submit::submission_header(run, workflow.digest()).map_err(storage)?;
    let inputs =
        OwnedRunInputsRecordV1::new(run, artifact.digest, source.digest, &bundle, workflow)
            .map_err(storage)?;
    let submission = RunSubmission::owned(source, artifact, inputs, header).map_err(storage)?;
    Ok(submission.with_run_time_limit(plan.deadline()))
}

fn strict_runtime(journal: Arc<FjallJournal>) -> Result<Runtime, Failure> {
    let config = vb_runtime::shard::ShardConfig {
        policy: RuntimePolicy::Strict,
        ..vb_runtime::shard::ShardConfig::default()
    };
    let journal = vb_runtime::journal::StorageRuntimeJournal::shared_strict(journal);
    Runtime::new(NonZeroUsize::MIN, config, journal).map_err(runtime_failed)
}

/// Each tick does one bounded piece of work. The runtime itself ends the run at its
/// deadline, so this loop ends too.
fn drive(runtime: &mut Runtime, plan: &FlowPlan, run: RunId) -> Result<(FlowValue, u64), Failure> {
    loop {
        runtime.tick_all().map_err(runtime_failed)?;
        let counters = runtime.counters_snapshot();
        if counters.runs_failed != 0 {
            let seconds = plan.deadline();
            let run = run.get();
            let message = format!("run {run} failed, or passed its deadline of {seconds}s");
            return Err(runtime_failed(message));
        }
        if counters.runs_completed != 0 {
            let result = finished_value(runtime, plan, run)?;
            return Ok((result, counters.steps_executed));
        }
    }
}

fn finished_value(
    runtime: &mut Runtime,
    plan: &FlowPlan,
    run: RunId,
) -> Result<FlowValue, Failure> {
    match runtime.take_result(run).map_err(runtime_failed)? {
        Some(finished) => match finished.value {
            ResultValue::Clean { value, store } => {
                plan.result(value, &store).map_err(runtime_failed)
            }
            ResultValue::Restricted => Err(runtime_failed("the result may not be shown")),
            ResultValue::Missing => Err(runtime_failed("the run named no result")),
        },
        None => Err(runtime_failed(format!("run {} left no result", run.get()))),
    }
}

fn report(finished: &Finished, output: OutputFormat) -> ExitCode {
    let result = finished.result.to_string();
    if output == OutputFormat::Text {
        outln_or_return!(
            "run {} completed, steps={}",
            finished.run.get(),
            finished.steps
        );
        outln_or_return!("result {result}");
        return ExitCode::SUCCESS;
    }
    let digest = finished.digest.as_bytes();
    let digest: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    let value: serde_json::Value = match serde_json::from_str(&result) {
        Ok(value) => value,
        Err(error) => {
            let message = format!("result encoding: {error}");
            write_failure_message(&message, output, CliExitCode::RuntimeFailed);
            return CliExitCode::RuntimeFailed.into();
        }
    };
    json_out_exit(
        &serde_json::json!({
            "success": true,
            "status": "completed",
            "run_id": finished.run.get(),
            "digest": digest,
            "steps": finished.steps,
            "result": value
        }),
        output,
    )
}
