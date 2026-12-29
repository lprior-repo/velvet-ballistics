use super::*;
use vb_storage::RetainedRunInputs;

#[test]
fn start_over_requires_fresh_host_secret() -> Result<(), Box<dyn std::error::Error>> {
    const KEY: &str = "VB_START_OVER_TEST_TOKEN";
    let _guard = journal_guard::acquire()?;
    for (mode, expected) in [
        ("strict", RuntimePolicy::Strict),
        ("journaled", RuntimePolicy::Journaled),
    ] {
        for defaults in [
            "inputs: {count: number}\n",
            "inputs:\n  config: {is: object, default: {}, fields: {count: {is: number, default: 3}}}\n",
        ] {
            let dir = tempfile::tempdir()?;
            let db = dir.path().join("journal");
            let yaml = dir.path().join("workflow.yaml");
            let input = dir.path().join("empty.bin");
            std::fs::write(
                &yaml,
                format!(
                    "version: velvet-ballistics/v1\nname: start_over\nwhen: {{manual: {{}}}}\nsecrets: {{token: {KEY}}}\n{defaults}steps:\n  - id: done\n    finish: {{result: '$secrets.token'}}\n"
                ),
            )?;
            let compiled = vb_compile::compile_workflow(&std::fs::read(&yaml)?)?;
            if defaults.contains("object") {
                std::fs::write(&input, b"")?;
            } else {
                std::fs::write(&input, postcard::to_allocvec(&vec![SlotValue::I64(41)])?)?;
            }
            let command = || std::process::Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"));
            let receipt = |output: Output| -> Result<RunId, Box<dyn std::error::Error>> {
                check_condition!(output.status.success(), "{output:?}");
                let value: serde_json::Value =
                    serde_saphyr::from_str(std::str::from_utf8(&output.stdout)?)?;
                Ok(RunId::new(
                    value
                        .get("run_id")
                        .and_then(serde_json::Value::as_u64)
                        .ok_or("missing run")?,
                ))
            };
            let old = receipt(
                command()
                    .arg("submit")
                    .arg(&yaml)
                    .arg("--input-bin")
                    .arg(&input)
                    .arg("--db")
                    .arg(&db)
                    .args(["--durability", mode, "--emit", "yaml"])
                    .env(KEY, "original-token")
                    .output()?,
            )?;
            std::fs::remove_file(&yaml)?;
            std::fs::remove_file(&input)?;
            let before = FjallJournal::open(&db, None)?.events_for_run_full(old)?;
            let mut retry = command();
            retry
                .args(["retry", &old.get().to_string(), "--from-start", "--db"])
                .arg(&db)
                .args(["--emit", "yaml"]);
            let missing = retry.env_remove(KEY).output()?;
            check_condition!(
                !missing.status.success()
                    && String::from_utf8_lossy(&missing.stderr).contains("SECRET_UNAVAILABLE"),
                "{missing:?}"
            );
            let new = receipt(retry.env(KEY, "fresh-token").output()?)?;
            check_condition!(old != new);
            let journal = FjallJournal::open(&db, None)?;
            check_assert_eq!(journal.events_for_run_full(old)?, before);
            let rows = journal.events_for_run_full(new)?;
            compare_admissions(&journal, &compiled, &before, &rows, expected)?;
            drop(journal);
            let resumed = command()
                .args(["resume", &new.get().to_string(), "--db"])
                .arg(&db)
                .env(KEY, "fresh-token")
                .output()?;
            check_condition!(
                resumed.status.success()
                    && String::from_utf8_lossy(&resumed.stdout).contains("run result: restricted"),
                "{resumed:?}"
            );
        }
    }
    Ok(())
}

fn compare_admissions(
    journal: &FjallJournal,
    workflow: &CompiledWorkflow,
    before: &[JournalEvent],
    after: &[JournalEvent],
    expected: RuntimePolicy,
) -> Result<(), Box<dyn std::error::Error>> {
    let read = |rows: &[JournalEvent]| -> Result<_, Box<dyn std::error::Error>> {
        let receipt = rows
            .iter()
            .find(|e| matches!(e, JournalEvent::RunAdmissionBudget { .. }))
            .ok_or("admission")?;
        let JournalEvent::RunAdmissionBudget {
            run,
            artifact_digest,
            policy,
            granted_capabilities,
            budget,
            policy_pin,
            ..
        } = receipt
        else {
            return Err("missing budget".into());
        };
        check_assert_eq!(*policy, expected);
        let inputs = journal
            .admitted_run_inputs(*run, *artifact_digest, workflow, receipt)?
            .ok_or("retained inputs")?;
        Ok((inputs, (granted_capabilities.clone(), *budget, *policy_pin)))
    };
    let (original, rights) = read(before)?;
    let (new, new_rights) = read(after)?;
    check_assert_eq!(rights, new_rights);
    match (original, new) {
        (RetainedRunInputs::Scalar(a), RetainedRunInputs::Scalar(b)) => {
            check_assert_eq!(a.inputs(), b.inputs());
            check_condition!(
                b.inputs()
                    .iter()
                    .any(|(_, value)| *value == SlotValue::I64(41))
            );
        }
        (RetainedRunInputs::Owned(a), RetainedRunInputs::Owned(b)) => {
            check_assert_eq!(a.roots(), b.roots());
            check_assert_eq!(a.checkpoint(), b.checkpoint());
        }
        _ => return Err("start-over changed input representation".into()),
    }
    Ok(())
}
