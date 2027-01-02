use crate::app_impl::prelude::*;
use vb_core::{CompiledWorkflow, RunId, RuntimePolicy};
use vb_storage::{FjallJournal, JournalError, JournalEvent, RetainedRunInputs, RunSubmission};

pub(super) fn cmd_retry_from_start(
    run: RunId,
    db: &std::path::Path,
    output: OutputFormat,
) -> ExitCode {
    let new_run = RunId::new(crate::submit::generate_submit_run_id());
    if let Err((code, reason)) = start_over(db, run, new_run) {
        let message = format!("run {} cannot be started over: {reason}", run.get());
        if output == OutputFormat::Text {
            errln!("{message}");
        } else {
            json_error(
                &serde_json::json!({"success": false, "error": message}),
                output,
            );
        }
        return code.into();
    }
    if output != OutputFormat::Text {
        emit_json_or_return!(
            &serde_json::json!({"success": true, "old_run_id": run.get(), "run_id": new_run.get(), "status": "submitted"}),
            output
        );
    } else {
        outln!("run {} started over as {}", run.get(), new_run.get());
    }
    ExitCode::SUCCESS
}

type Failure = (CliExitCode, String);

fn storage(error: JournalError) -> Failure {
    (CliExitCode::StorageError, error.to_string())
}

fn unavailable(reason: &str) -> Failure {
    (CliExitCode::LifecycleError, reason.to_owned())
}

fn start_over(db: &std::path::Path, run: RunId, new_run: RunId) -> Result<(), Failure> {
    let journal = FjallJournal::open(db, None).map_err(storage)?;
    let events = journal.events_for_run(run).map_err(storage)?;
    let (receipt, digest, policy, grants) =
        admission(&events).ok_or_else(|| unavailable("no accepted admission"))?;
    let record = journal
        .compiled_ir(digest)
        .map_err(storage)?
        .ok_or_else(|| unavailable("accepted artifact is missing"))?;
    let artifact: vb_storage::AcceptedArtifact =
        postcard::from_bytes(&record.ir).map_err(|error| {
            (
                CliExitCode::StorageError,
                format!("artifact decode failed: {error}"),
            )
        })?;
    let workflow = vb_storage::admission::verify_accepted_artifact_for_policy(&artifact, policy)
        .map_err(storage)?;
    crate::run_compiled_runtime::secret_presence::check(&workflow).map_err(|_| {
        unavailable("SECRET_UNAVAILABLE: supply the workflow's required environment secrets again")
    })?;
    let inputs = journal
        .admitted_run_inputs(run, digest, &workflow, receipt)
        .map_err(storage)?
        .ok_or_else(|| unavailable("inputs are not retained"))?;
    let mut submission =
        rebuild(&journal, new_run, artifact, &workflow, inputs)?.with_granted_capabilities(grants);
    if let Some(limit) = run_time_limit(receipt) {
        submission = submission.with_run_time_limit(limit);
    }
    journal
        .commit_run_submission(&submission, policy)
        .map_err(storage)?;
    Ok(())
}

fn rebuild(
    journal: &FjallJournal,
    run: RunId,
    artifact: vb_storage::AcceptedArtifact,
    workflow: &CompiledWorkflow,
    inputs: RetainedRunInputs,
) -> Result<RunSubmission, Failure> {
    // The source bytes, compiled workflow, and issued artifact have distinct identities.
    let digest = match &inputs {
        RetainedRunInputs::Scalar(record) => record.source_digest(),
        RetainedRunInputs::Owned(record) => record.source_digest(),
    };
    let source = journal
        .workflow_source(digest)
        .map_err(storage)?
        .ok_or_else(|| unavailable("workflow source is missing"))?;
    let header = crate::submit::submission_header(run, workflow.digest()).map_err(storage)?;
    match inputs {
        RetainedRunInputs::Scalar(record) => {
            let roots = record.inputs().to_vec().into_boxed_slice();
            let retained =
                vb_storage::RunInputsRecord::new(run, artifact.digest, digest, workflow, roots)
                    .map_err(storage)?;
            RunSubmission::new(source, artifact, retained, header)
        }
        RetainedRunInputs::Owned(record) => {
            let bundle = record.restore(workflow).map_err(storage)?;
            let retained = vb_storage::OwnedRunInputsRecordV1::new(
                run,
                artifact.digest,
                digest,
                &bundle,
                workflow,
            )
            .map_err(storage)?;
            RunSubmission::owned(source, artifact, retained, header)
        }
    }
    .map_err(storage)
}

/// The first run may have had a shorter limit than its plan allows. Keep it.
fn run_time_limit(receipt: &JournalEvent) -> Option<core::num::NonZeroU64> {
    match receipt {
        JournalEvent::RunAdmissionBudget { budget, .. } => {
            core::num::NonZeroU64::new(budget.max_run_time_seconds)
        }
        _ => None,
    }
}

fn admission(
    events: &[JournalEvent],
) -> Option<(
    &JournalEvent,
    vb_core::WorkflowDigest,
    RuntimePolicy,
    vb_core::CapabilitySet,
)> {
    events.iter().find_map(|event| match event {
        JournalEvent::RunAdmission {
            artifact_digest,
            policy,
            granted_capabilities,
            ..
        }
        | JournalEvent::RunAdmissionBudget {
            artifact_digest,
            policy,
            granted_capabilities,
            ..
        } => Some((
            event,
            *artifact_digest,
            *policy,
            granted_capabilities.clone(),
        )),
        _ => None,
    })
}
