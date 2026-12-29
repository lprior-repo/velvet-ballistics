use crate::app_impl::prelude::*;
use vb_storage::admission::prepare_compiled_artifact;

type TypedInputs = Box<[(vb_core::SlotIdx, vb_core::SlotValue)]>;

struct PreparedSubmission {
    admission: vb_storage::RunSubmission,
    run: vb_core::RunId,
    digest: vb_core::WorkflowDigest,
    step_count: u16,
}

pub(crate) fn cmd_submit(
    workflow: &std::path::Path,
    input_bin: &std::path::Path,
    db: &std::path::Path,
    durability: DurabilityMode,
    output: OutputFormat,
) -> ExitCode {
    if durability == DurabilityMode::None {
        write_failure_message(
            "durability none cannot be submitted: a stored run needs strict or journaled",
            output,
            CliExitCode::ValidationFailed,
        );
        return CliExitCode::ValidationFailed.into();
    }
    let prepared = match prepare_submission(workflow, input_bin, durability, output) {
        Ok(prepared) => prepared,
        Err(code) => return code,
    };
    if let Err(error) = commit_submission(db, &prepared.admission, durability) {
        write_failure_message(&error.to_string(), output, CliExitCode::StorageError);
        return CliExitCode::StorageError.into();
    }
    emit_submission(&prepared, durability, output)
}

fn prepare_submission(
    workflow: &std::path::Path,
    input_bin: &std::path::Path,
    durability: DurabilityMode,
    output: OutputFormat,
) -> Result<PreparedSubmission, ExitCode> {
    let input = read_file(input_bin, output, CliExitCode::ValidationFailed)?;
    let source = read_file(workflow, output, CliExitCode::ValidationFailed)?;
    let compiled = compile_submission(&source, output)?;
    let inputs = map_runtime_inputs(&compiled, &input).map_err(|error| {
        write_failure_message(&error.to_string(), output, CliExitCode::ValidationFailed);
        ExitCode::from(CliExitCode::ValidationFailed)
    })?;
    let prepared = prepare_records(source, &compiled, inputs, durability).map_err(|error| {
        write_failure_message(&error.to_string(), output, CliExitCode::ValidationFailed);
        ExitCode::from(CliExitCode::ValidationFailed)
    })?;
    crate::run_compiled_runtime::secret_presence::check(&compiled).map_err(|error| {
        write_failure_message(&error.to_string(), output, CliExitCode::RuntimeFailed);
        ExitCode::from(CliExitCode::RuntimeFailed)
    })?;
    Ok(prepared)
}

fn compile_submission(
    source: &[u8],
    output: OutputFormat,
) -> Result<vb_core::CompiledWorkflow, ExitCode> {
    let compiled = vb_compile::compile_workflow(source).map_err(|errors| -> ExitCode {
        if output != OutputFormat::Text {
            json_error(
                &serde_json::json!({
                    "success": false, "error": "compilation failed",
                    "errors": errors.0.iter().map(ToString::to_string).collect::<Vec<_>>()
                }),
                output,
            );
        } else {
            for error in &errors.0 {
                errln!("compile error: {error}");
            }
        }
        CliExitCode::CompileFailed.into()
    })?;
    crate::action_specs::reject_unknown_actions(&compiled, output, CliExitCode::CompileFailed)?;
    Ok(compiled)
}

fn prepare_records(
    source: Vec<u8>,
    compiled: &vb_core::CompiledWorkflow,
    inputs: TypedInputs,
    durability: DurabilityMode,
) -> Result<PreparedSubmission, vb_storage::JournalError> {
    let artifact = prepare_compiled_artifact(compiled, submission_policy(durability), &[])?;
    let run = vb_core::RunId::new(generate_submit_run_id());
    let source_record = source_record(source);
    let header = submission_header(run, compiled.digest())?;
    let admission =
        if compiled
            .input_slots()
            .iter()
            .any(|slot| slot.constraint.default_cold.is_some())
        {
            let mut store = vb_core::value_store::ValueStore::with_max_slots(
                compiled.resource_contract().max_slots,
            );
            if let Some(metadata) = compiled.source_metadata() {
                vb_core::workflow::source_metadata::seed_source_symbols(metadata, &mut store)
                    .map_err(|error| {
                        vb_storage::OwnedInputError::Bundle(
                            vb_core::root_bundle::OwnedRootBundleError::Checkpoint(error),
                        )
                    })?;
            }
            let roots = inputs
                .iter()
                .map(|(slot, value)| {
                    let secret = compiled.input_slots().iter().any(|input| {
                        input.slot == *slot && input.constraint.secretness.is_secret()
                    });
                    (
                        *slot,
                        *value,
                        if secret {
                            vb_core::Taint::Secret
                        } else {
                            vb_core::Taint::Clean
                        },
                    )
                })
                .collect::<Vec<_>>()
                .into_boxed_slice();
            let bundle =
                vb_core::root_bundle::OwnedRootBundle::new(roots, store.checkpoint_v1(), compiled)
                    .map_err(vb_storage::OwnedInputError::Bundle)?;
            let retained = vb_storage::OwnedRunInputsRecordV1::new(
                run,
                artifact.digest,
                source_record.digest,
                &bundle,
                compiled,
            )?;
            vb_storage::RunSubmission::owned(source_record, artifact, retained, header)?
        } else {
            let retained = vb_storage::RunInputsRecord::new(
                run,
                artifact.digest,
                source_record.digest,
                compiled,
                inputs,
            )?;
            vb_storage::RunSubmission::new(source_record, artifact, retained, header)?
        };
    Ok(PreparedSubmission {
        admission,
        run,
        digest: compiled.digest(),
        step_count: compiled.node_count(),
    })
}

fn source_record(source: Vec<u8>) -> vb_storage::WorkflowSourceRecord {
    let digest = vb_core::WorkflowDigest::from_bytes(blake3::hash(&source).into());
    vb_storage::WorkflowSourceRecord { digest, source }
}

pub(crate) fn submission_header(
    run: vb_core::RunId,
    compiled_digest: vb_core::WorkflowDigest,
) -> Result<vb_storage::RunHeaderRecord, vb_storage::JournalError> {
    submission_header_at(
        run,
        compiled_digest,
        SystemTime::now().duration_since(UNIX_EPOCH).ok(),
    )
}

fn submission_header_at(
    run: vb_core::RunId,
    compiled_digest: vb_core::WorkflowDigest,
    accepted_at: Option<std::time::Duration>,
) -> Result<vb_storage::RunHeaderRecord, vb_storage::JournalError> {
    let accepted_at_ms = accepted_at_millis(accepted_at)?;
    Ok(vb_storage::RunHeaderRecord {
        run,
        workflow_id: vb_core::WorkflowId::new(0),
        compiled_digest,
        status: vb_storage::records::RunHeaderStatus::PENDING.as_byte(),
        accepted_at_ms,
    })
}

fn accepted_at_millis(
    duration: Option<std::time::Duration>,
) -> Result<u64, vb_storage::JournalError> {
    let duration = duration.ok_or(vb_storage::JournalError::ClockUnavailable)?;
    u64::try_from(duration.as_millis()).map_err(|_| vb_storage::JournalError::InvalidConfig {
        field: "accepted_at_ms",
        reason: "clock_overflow",
    })
}

fn commit_submission(
    db: &std::path::Path,
    submission: &vb_storage::RunSubmission,
    durability: DurabilityMode,
) -> Result<(), vb_storage::JournalError> {
    let journal = vb_storage::FjallJournal::open(db, None)?;
    journal.commit_run_submission(submission, submission_policy(durability))
}

pub(crate) fn submission_policy(mode: DurabilityMode) -> vb_core::RuntimePolicy {
    match mode {
        DurabilityMode::Strict => vb_core::RuntimePolicy::Strict,
        DurabilityMode::Journaled => vb_core::RuntimePolicy::Journaled,
        DurabilityMode::None => vb_core::RuntimePolicy::Relaxed,
    }
}

fn emit_submission(
    prepared: &PreparedSubmission,
    durability: DurabilityMode,
    output: OutputFormat,
) -> ExitCode {
    let digest_hex = workflow_digest_hex(prepared.digest);
    let receipt = if output != OutputFormat::Text {
        crate::output::json_out(
            &serde_json::json!({
                "run_id": prepared.run.get(), "digest": digest_hex,
                "status": "submitted", "step_count": prepared.step_count,
            }),
            output,
        )
    } else {
        emit_submission_text(prepared, durability, &digest_hex)
    };
    // Binary receipts need not end with a newline. Observe a buffered write
    // failure here, not during process shutdown after returning success.
    let delivered = receipt.and_then(|()| {
        std::io::Write::flush(&mut std::io::stdout()).map_err(crate::output::OutputError::Stdout)
    });
    if let Err(error) = delivered {
        // Admission already committed. Only the receipt failed: identify the
        // existing run instead of suggesting a storage retry with a new ID.
        let run = prepared.run.get();
        write_contract_error_json(
            &serde_json::json!({
                "error": "submission_receipt_failed", "status": "submitted",
                "run_id": run, "retryable": false,
                "message": format!("submitted run {run}; receipt failed: {error}. Inspect this run, do not resubmit"),
            }),
            output,
        );
        return CliExitCode::IpcError.into();
    }
    CliExitCode::Success.into()
}

fn workflow_digest_hex(digest: vb_core::WorkflowDigest) -> String {
    digest
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn emit_submission_text(
    prepared: &PreparedSubmission,
    durability: DurabilityMode,
    digest_hex: &str,
) -> Result<(), crate::output::OutputError> {
    write_stdout_line_checked(format_args!("submitted run {}", prepared.run.get()))?;
    write_stdout_line_checked(format_args!("  digest:     {digest_hex}"))?;
    write_stdout_line_checked(format_args!("  steps:      {}", prepared.step_count))?;
    write_stdout_line_checked(format_args!(
        "  durability: {}",
        durability_as_str(durability)
    ))?;
    write_stdout_line_checked(format_args!("  status:     submitted"))
}

pub(crate) fn durability_as_str(mode: DurabilityMode) -> &'static str {
    match mode {
        DurabilityMode::Strict => "strict",
        DurabilityMode::Journaled => "journaled",
        DurabilityMode::None => "none",
    }
}

pub(crate) fn generate_submit_run_id() -> u64 {
    let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        return u64::MAX;
    };
    match u64::try_from(now.as_nanos()) {
        Ok(value) => value,
        Err(_) => now.as_secs(),
    }
}

#[cfg(test)]
mod tests {
    use super::submission_header_at;

    #[test]
    fn submission_header_clock_failures_are_typed() {
        let run = vb_core::RunId::new(1);
        let digest = vb_core::WorkflowDigest::from_bytes([0; 32]);
        assert!(matches!(
            submission_header_at(run, digest, None),
            Err(vb_storage::JournalError::ClockUnavailable)
        ));
        assert!(matches!(
            submission_header_at(run, digest, Some(std::time::Duration::from_secs(u64::MAX))),
            Err(vb_storage::JournalError::InvalidConfig {
                field: "accepted_at_ms",
                reason: "clock_overflow"
            })
        ));
    }
}
