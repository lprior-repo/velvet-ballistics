use super::*;

#[test]
fn recovery_inventory_replays_every_tlc_admission_identity() -> TestResult {
    let mut rows = include_str!("../../../../tests/fixtures/recovery_inventory.hex")
        .lines()
        .skip(2);
    let cases = rows.next().ok_or("missing identity decisions")?;
    check_assert_eq!(cases.len(), 32);
    check_assert_eq!(rows.count(), 1);
    let workflow = workflow()?;
    let mut artifact = vb_storage::admission::prepare_compiled_artifact(
        &workflow,
        RuntimePolicy::Strict,
        &[contract()?],
    )?;
    let run = RunId::new(201);
    let admission = RunAdmission::with_budget(
        artifact.digest,
        run,
        CapabilitySet::empty(),
        RuntimePolicy::Strict,
        AggregateResourceBudget::from_workflow(&workflow)?,
    )
    .with_policy_pin(vb_storage::RunPolicyPin::Pinned(artifact.policy_digest))
    .with_input_digest(vb_storage::RunInputBinding::Digest(input_digest()?));
    let foreign = WorkflowDigest::from_bytes([71; 32]);
    let other = WorkflowDigest::from_bytes([72; 32]);
    check_assert_ne!(foreign, workflow.digest());
    check_assert_ne!(other, workflow.digest());
    check_assert_ne!(foreign, artifact.digest);
    for (mask, code) in cases.bytes().enumerate() {
        let expected_workflow = if mask & 16 == 0 {
            workflow.digest()
        } else {
            foreign
        };
        artifact.digest = if mask & 4 == 0 {
            admission.artifact_digest()
        } else {
            foreign
        };
        artifact.source_digest = if mask & 8 == 0 {
            expected_workflow
        } else {
            other
        };
        let evidence = RecoveredAdmissionEvidence {
            context: RecoveredAdmissionContext {
                run: if mask & 1 == 0 { run } else { RunId::new(202) },
                expected_workflow,
                runtime_policy: if mask & 2 == 0 {
                    RuntimePolicy::Strict
                } else {
                    RuntimePolicy::Relaxed
                },
            },
            admission: &admission,
            artifact: &artifact,
            workflow: &workflow,
        };
        let expected = match code {
            b'0' => Ok(()),
            b'1' => Err("admission_run_mismatch"),
            b'2' => Err("admission_policy_mismatch"),
            b'3' => Err("artifact_digest_mismatch"),
            b'4' => Err("workflow_digest_mismatch"),
            _ => return Err("unknown identity decision".into()),
        };
        check_assert_eq!(
            validate_recovered_admission_evidence(evidence),
            expected.map_err(|reason| RuntimeError::RecoveryCannotResume {
                reason: reason.to_owned()
            }),
            "mask {mask}"
        );
    }
    Ok(())
}

#[test]
fn admission_evidence_precedence() -> proptest::test_runner::TestCaseResult {
    let digest = WorkflowDigest::from_bytes([8; 32]);
    for mask in 0u8..8 {
        let run = RunId::new(202);
        let mut record = if mask & 1 == 0 {
            RunAdmission::new(digest, run, CapabilitySet::empty(), RuntimePolicy::Strict)
        } else {
            RunAdmission::with_budget(
                digest,
                run,
                CapabilitySet::empty(),
                RuntimePolicy::Strict,
                descriptor(1),
            )
        };
        if mask & 2 != 0 {
            record = record.with_input_digest(vb_storage::RunInputBinding::Digest(digest));
        }
        if mask & 4 != 0 {
            record = record.with_policy_pin(vb_storage::RunPolicyPin::Pinned(digest));
        }
        let expected = match mask {
            1 | 5 => Err(cannot_resume_error("admission_input_binding_missing")),
            3 => Err(cannot_resume_error("admission_policy_pin_missing")),
            7 => Ok(()),
            _ => Err(cannot_resume_error("admission_budget_missing")),
        };
        proptest::prop_assert_eq!(validate_current_admission(&record), expected);
    }
    Ok(())
}

#[test]
fn policy_evidence_distinguishes_absence_and_disagreement() -> TestResult {
    let plan = workflow()?;
    let mut artifact = vb_storage::admission::prepare_compiled_artifact(
        &plan,
        RuntimePolicy::Strict,
        &[contract()?],
    )?;
    let record = RunAdmission::new(
        artifact.digest,
        RunId::new(204),
        CapabilitySet::empty(),
        RuntimePolicy::Strict,
    );
    check_assert_eq!(
        validate_recovered_policy_pin(&record, &artifact),
        Err(cannot_resume_error("admission_policy_pin_missing"))
    );
    let record = record.with_policy_pin(vb_storage::RunPolicyPin::Pinned(artifact.policy_digest));
    validate_recovered_policy_pin(&record, &artifact)?;
    validate_recovered_policy_digest(&artifact, &plan)?;
    artifact.policy_digest = WorkflowDigest::from_bytes([71; 32]);
    check_assert_eq!(
        validate_recovered_policy_pin(&record, &artifact),
        Err(cannot_resume_error("admission_policy_pin_mismatch"))
    );
    check_assert_eq!(
        validate_recovered_policy_digest(&artifact, &plan),
        Err(cannot_resume_error("admission_policy_mismatch"))
    );
    Ok(())
}
