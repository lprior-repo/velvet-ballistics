use super::*;

#[test]
fn recovery_inventory_replays_every_tlc_admission_identity() -> TestResult {
    let mut rows = include_str!("../../../../tests/fixtures/recovery_inventory.hex")
        .lines()
        .skip(2);
    let cases = rows.next().ok_or("missing identity decisions")?;
    assert_eq!(cases.len(), 32);
    assert_eq!(rows.count(), 1);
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
    assert_ne!(foreign, workflow.digest());
    assert_ne!(other, workflow.digest());
    assert_ne!(foreign, artifact.digest);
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
        assert_eq!(
            validate_recovered_admission_evidence(evidence),
            expected.map_err(|reason| RuntimeError::RecoveryCannotResume {
                reason: reason.to_owned()
            }),
            "mask {mask}"
        );
    }
    Ok(())
}
