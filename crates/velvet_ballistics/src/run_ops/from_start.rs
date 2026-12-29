use crate::app_impl::prelude::*;

pub(super) fn cmd_retry_from_start(
    run: vb_core::RunId,
    db: &std::path::Path,
    output: OutputFormat,
) -> ExitCode {
    let journal = match vb_storage::FjallJournal::open(db, None) {
        Ok(journal) => journal,
        Err(error) => {
            return report(
                output,
                CliExitCode::StorageError,
                format!("opening journal for run {} failed: {error}", run.get()),
            );
        }
    };
    let events = match journal.events_for_run(run) {
        Ok(events) => events,
        Err(error) => {
            return report(
                output,
                CliExitCode::StorageError,
                format!("reading run {} failed: {error}", run.get()),
            );
        }
    };
    let Some((artifact_digest, policy, grants)) = admission(&events) else {
        return report(
            output,
            CliExitCode::LifecycleError,
            format!(
                "run {} has no accepted admission; retry --from-start is unavailable",
                run.get()
            ),
        );
    };
    let Some(artifact_record) = (match journal.compiled_ir(artifact_digest) {
        Ok(record) => record,
        Err(error) => {
            return report(
                output,
                CliExitCode::StorageError,
                format!("reading run {} artifact failed: {error}", run.get()),
            );
        }
    }) else {
        return report(
            output,
            CliExitCode::StorageError,
            format!(
                "run {} accepted artifact is missing; retry --from-start is unavailable",
                run.get()
            ),
        );
    };
    let artifact: vb_storage::AcceptedArtifact = match postcard::from_bytes(&artifact_record.ir) {
        Ok(artifact) => artifact,
        Err(error) => {
            return report(
                output,
                CliExitCode::StorageError,
                format!("run {} artifact decode failed: {error}", run.get()),
            );
        }
    };
    let workflow =
        match vb_storage::admission::verify_accepted_artifact_for_policy(&artifact, policy) {
            Ok(workflow) => workflow,
            Err(error) => {
                return report(
                    output,
                    CliExitCode::LifecycleError,
                    format!("run {} cannot be started over: {error}", run.get()),
                );
            }
        };
    let Some(source) = (match journal.workflow_source(artifact.source_digest) {
        Ok(source) => source,
        Err(error) => {
            return report(
                output,
                CliExitCode::StorageError,
                format!("reading run {} source failed: {error}", run.get()),
            );
        }
    }) else {
        return report(
            output,
            CliExitCode::StorageError,
            format!(
                "run {} workflow source is missing; retry --from-start is unavailable",
                run.get()
            ),
        );
    };
    let Some(inputs) =
        (match journal.retained_run_inputs_for_recovery(run, artifact.digest, &workflow) {
            Ok(inputs) => inputs,
            Err(error) => {
                return report(
                    output,
                    CliExitCode::LifecycleError,
                    secret_refusal(run, error),
                );
            }
        })
    else {
        return report(
            output,
            CliExitCode::LifecycleError,
            secret_refusal(run, "inputs are not retained"),
        );
    };
    let vb_storage::RetainedRunInputs::Scalar(inputs) = inputs else {
        return report(
            output,
            CliExitCode::LifecycleError,
            secret_refusal(run, "secret inputs require new values"),
        );
    };
    let new_run = vb_core::RunId::new(crate::submit::generate_submit_run_id());
    let inputs = match vb_storage::RunInputsRecord::new(
        new_run,
        artifact.digest,
        source.digest,
        &workflow,
        inputs.inputs().to_vec().into_boxed_slice(),
    ) {
        Ok(inputs) => inputs,
        Err(error) => {
            return report(
                output,
                CliExitCode::ValidationFailed,
                format!("run {} retained inputs are invalid: {error}", run.get()),
            );
        }
    };
    let header = match crate::submit::submission_header(new_run, artifact.digest) {
        Ok(header) => header,
        Err(error) => {
            return report(
                output,
                CliExitCode::StorageError,
                format!("new run header failed: {error}"),
            );
        }
    };
    let submission = match vb_storage::RunSubmission::new(source, artifact, inputs, header) {
        Ok(submission) => submission.with_granted_capabilities(grants),
        Err(error) => {
            return report(
                output,
                CliExitCode::StorageError,
                format!("new run admission failed: {error}"),
            );
        }
    };
    if let Err(error) = journal.commit_run_submission(&submission, policy) {
        return report(
            output,
            CliExitCode::StorageError,
            format!("new run admission failed: {error}"),
        );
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

fn admission(
    events: &[vb_storage::JournalEvent],
) -> Option<(
    vb_core::WorkflowDigest,
    vb_core::RuntimePolicy,
    vb_core::CapabilitySet,
)> {
    events.iter().find_map(|event| match event {
        vb_storage::JournalEvent::RunAdmission {
            artifact_digest,
            policy,
            granted_capabilities,
            ..
        }
        | vb_storage::JournalEvent::RunAdmissionBudget {
            artifact_digest,
            policy,
            granted_capabilities,
            ..
        } => Some((*artifact_digest, *policy, granted_capabilities.clone())),
        _ => None,
    })
}

fn secret_refusal(run: vb_core::RunId, reason: impl std::fmt::Display) -> String {
    format!(
        "run {} cannot be started over: {reason}; secret inputs must be supplied again, and retry without --from-start redrives the failed step",
        run.get()
    )
}

fn report(output: OutputFormat, code: CliExitCode, message: String) -> ExitCode {
    if output != OutputFormat::Text {
        json_error(
            &serde_json::json!({ "success": false, "error": message }),
            output,
        );
    } else {
        errln!("{message}");
    }
    code.into()
}
