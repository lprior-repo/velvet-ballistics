#[cfg(test)]
#[macro_use]
#[path = "../support/test_assertions.rs"]
mod test_assertions;

#[path = "../support/journal_guard.rs"]
mod journal_guard;

use std::{fs, path::Path, process::Command};
use vb_core::{RunId, SlotValue, Taint};
use vb_storage::{AcceptedArtifact, EventSeq, FjallJournal, JournalEvent};

const INPUT_FINISH: &str = "version: velvet-ballistics/v1\nname: retained_finish\nwhen:\n  manual: {}\ninputs:\n  count: number\nsteps:\n  - id: done\n    finish:\n      result: $input.count\n";

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn submit(
    yaml: &Path,
    input: &Path,
    db: &Path,
    mode: &str,
) -> Result<RunId, Box<dyn std::error::Error>> {
    let result = Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .arg("submit")
        .arg(yaml)
        .arg("--input-bin")
        .arg(input)
        .arg("--db")
        .arg(db)
        .args(["--durability", mode, "--emit", "yaml"])
        .output()?;
    check_assert_eq!(
        result.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    check_condition!(result.stderr.is_empty());
    let receipt: serde_json::Value = serde_saphyr::from_str(&String::from_utf8(result.stdout)?)?;
    check_assert_eq!(
        receipt.get("status").and_then(serde_json::Value::as_str),
        Some("submitted")
    );
    Ok(RunId::new(
        receipt
            .get("run_id")
            .and_then(serde_json::Value::as_u64)
            .ok_or("missing run")?,
    ))
}

fn execute_retained(
    journal: &FjallJournal,
    run: RunId,
) -> Result<vb_core::engine::EngineSignal, Box<dyn std::error::Error>> {
    let retained = journal.run_inputs(run)?.ok_or("missing retained inputs")?;
    let artifact_record = journal
        .compiled_ir(retained.artifact_digest())?
        .ok_or("missing artifact")?;
    let artifact: AcceptedArtifact = postcard::from_bytes(&artifact_record.ir)?;
    check_assert_eq!(
        vb_storage::admission::accepted_artifact_digest(&artifact)?,
        retained.artifact_digest()
    );
    let compiled = vb_storage::admission::verify_accepted_artifact(&artifact)?;
    retained.validate_workflow(&compiled)?;
    let mut frame = vb_core::engine::new_run_frame(run, &compiled)?;
    vb_runtime::shard::helpers::seed_input_slots(&mut frame, retained.inputs(), &compiled)?;
    Ok(vb_core::engine::run_until_blocked(
        &compiled,
        &mut frame,
        vb_core::engine::StepBudget::MAX,
        &mut vb_core::value_store::ValueStore::new(),
    )?)
}

#[test]
fn submitted_values_survive_process_exit_and_reopen_and_drive_numeric_ir() -> TestResult {
    let _guard = crate::journal_guard::acquire()?;
    for mode in ["journaled", "strict"] {
        for value in [i64::MIN, -7, 0, 41, i64::MAX] {
            let directory = tempfile::tempdir()?;
            let yaml = directory.path().join("workflow.yaml");
            let input = directory.path().join("input.bin");
            let db = directory.path().join("journal");
            fs::write(&yaml, INPUT_FINISH)?;
            fs::write(&input, postcard::to_allocvec(&vec![SlotValue::I64(value)])?)?;
            let run = submit(&yaml, &input, &db, mode)?;
            fs::remove_file(&yaml)?;
            fs::remove_file(&input)?;
            for _reopen in 0..2 {
                let journal = FjallJournal::open(&db, None)?;
                let retained = journal
                    .run_inputs(run)?
                    .ok_or("missing inputs after reopen")?;
                check_assert_eq!(
                    retained
                        .inputs()
                        .iter()
                        .map(|(_, value)| *value)
                        .collect::<Vec<_>>(),
                    [SlotValue::I64(value)]
                );
                let events = journal.events_for_run(run)?;
                let header = journal.run_header(run)?.ok_or("missing run header")?;
                let artifact_record = journal
                    .compiled_ir(retained.artifact_digest())?
                    .ok_or("missing accepted artifact")?;
                let artifact: AcceptedArtifact = postcard::from_bytes(&artifact_record.ir)?;
                let compiled = vb_storage::admission::verify_accepted_artifact(&artifact)?;
                let policy = if mode == "strict" {
                    vb_core::RuntimePolicy::Strict
                } else {
                    vb_core::RuntimePolicy::Journaled
                };
                check_assert_eq!(
                    events,
                    vec![
                        JournalEvent::RunAccepted {
                            run,
                            seq: EventSeq::new(0),
                            workflow: retained.workflow_digest(),
                        },
                        JournalEvent::RunAdmissionBudget {
                            run,
                            seq: EventSeq::new(1),
                            artifact_digest: retained.artifact_digest(),
                            input_digest: vb_storage::RunInputBinding::Digest(
                                retained.input_digest(),
                            ),
                            policy_pin: vb_storage::RunPolicyPin::Pinned(artifact.policy_digest,),
                            granted_capabilities: vb_core::CapabilitySet::empty(),
                            policy,
                            budget: vb_core::AggregateResourceBudget::from_workflow(&compiled,)?,
                        },
                        JournalEvent::CompatibilityDecisionEvent {
                            run,
                            seq: EventSeq::new(2),
                            decision: vb_storage::compat::decide_boundary(
                                vb_storage::compat::artifact_ir_version_inputs(
                                    artifact.artifact_version,
                                ),
                                vb_storage::compat::schema_version_digest(
                                    artifact.artifact_version,
                                ),
                                vb_storage::compat::schema_version_digest(
                                    vb_storage::compat::CURRENT_IR_VERSION,
                                ),
                            ),
                        },
                        JournalEvent::RunBudgetOriginEvent {
                            run,
                            seq: EventSeq::new(3),
                            started_millis: header.accepted_at_ms,
                        },
                    ]
                );
                let admission = events.get(1).ok_or("missing admission")?;
                retained.validate_admission(admission)?;
                check_assert_eq!(
                    execute_retained(&journal, run)?,
                    vb_core::engine::EngineSignal::Finished(SlotValue::I64(value), Taint::Clean)
                );
            }
        }
    }
    Ok(())
}

#[test]
fn dangling_arena_input_is_rejected_before_creating_database() -> TestResult {
    let _guard = crate::journal_guard::acquire()?;
    let yaml = INPUT_FINISH.replace("count: number", "count: list<number>");
    for mode in ["journaled", "strict"] {
        let directory = tempfile::tempdir()?;
        let workflow = directory.path().join("workflow.yaml");
        let input = directory.path().join("input.bin");
        let db = directory.path().join("journal");
        fs::write(&workflow, &yaml)?;
        fs::write(
            &input,
            postcard::to_allocvec(&vec![SlotValue::List(vb_core::ListId::new(0))])?,
        )?;
        let result = Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
            .arg("submit")
            .arg(workflow)
            .arg("--input-bin")
            .arg(input)
            .arg("--db")
            .arg(&db)
            .args(["--durability", mode])
            .output()?;
        check_assert_eq!(result.status.code(), Some(2));
        check_condition!(result.stdout.is_empty());
        check_assert_eq!(
            String::from_utf8_lossy(&result.stderr),
            "runtime input schema mismatch\n"
        );
        check_condition!(!db.try_exists()?);
    }
    Ok(())
}

#[path = "../../src/cli_postcard.rs"]
mod cli_postcard;

fn closed_pipe_submit(
    db: &Path,
    mode: &str,
    emit: &str,
) -> Result<std::process::Output, Box<dyn std::error::Error>> {
    let root = db.parent().ok_or("missing fixture directory")?;
    let yaml = root.join("workflow.yaml");
    let input = root.join("input.bin");
    fs::write(&yaml, INPUT_FINISH)?;
    fs::write(&input, postcard::to_allocvec(&vec![SlotValue::I64(41)])?)?;
    // Close before spawn: even a one-write child deterministically sees EPIPE.
    let (reader, writer) = std::io::pipe()?;
    drop(reader);
    Ok(Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .arg("submit")
        .arg(yaml)
        .arg("--input-bin")
        .arg(input)
        .arg("--db")
        .arg(db)
        .args(["--durability", mode, "--emit", emit])
        .stdout(writer)
        .output()?)
}

#[test]
fn closed_pipe_after_commit_identifies_one_durable_run_without_storage_retry() -> TestResult {
    let _guard = journal_guard::acquire()?;
    for emit in ["yaml", "text", "postcard"] {
        for mode in ["strict", "journaled"] {
            let root = tempfile::tempdir()?;
            let db = root.path().join("journal");
            let output = closed_pipe_submit(&db, mode, emit)?;
            let journal = FjallJournal::open(&db, None)?;
            let headers = journal.run_headers()?;
            let [header] = headers.as_slice() else {
                return Err(format!(
                    "{mode}/{emit}: expected exactly one committed run, got {}",
                    headers.len()
                )
                .into());
            };
            check_condition!(journal.run_inputs(header.run)?.is_some());
            check_assert_eq!(output.status.code(), Some(6), "{mode}/{emit}");
            if emit == "text" {
                let message = String::from_utf8(output.stderr)?;
                check_condition!(message.contains(&format!("submitted run {}", header.run.get())));
                check_condition!(message.contains("do not resubmit"));
            } else {
                let diagnostic: serde_json::Value = if emit == "yaml" {
                    serde_saphyr::from_str(std::str::from_utf8(&output.stderr)?)?
                } else {
                    cli_postcard::decode_postcard_json(&output.stderr)?.1
                };
                check_assert_eq!(
                    diagnostic.get("run_id").and_then(serde_json::Value::as_u64),
                    Some(header.run.get())
                );
                check_assert_eq!(
                    diagnostic.get("status").and_then(serde_json::Value::as_str),
                    Some("submitted")
                );
                check_assert_eq!(
                    diagnostic
                        .get("retryable")
                        .and_then(serde_json::Value::as_bool),
                    Some(false)
                );
                check_assert_eq!(
                    diagnostic.get("error").and_then(serde_json::Value::as_str),
                    Some("submission_receipt_failed")
                );
            }
        }
    }
    Ok(())
}

#[test]
fn closed_pipe_before_commit_preserves_storage_failure() -> TestResult {
    let _guard = journal_guard::acquire()?;
    let root = tempfile::tempdir()?;
    let db = root.path().join("not-a-directory");
    fs::write(&db, b"blocked")?;
    let output = closed_pipe_submit(&db, "strict", "yaml")?;
    check_assert_eq!(output.status.code(), Some(5));
    let message = String::from_utf8(output.stderr)?;
    check_condition!(!message.contains("submitted"));
    check_assert_eq!(fs::read(db)?, b"blocked");
    Ok(())
}
