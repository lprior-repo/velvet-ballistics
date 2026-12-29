use super::*;
use crate::admission::RunAdmission;
use vb_core::RuntimePolicy;
use vb_storage::RunPolicyPin;

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn recovered_plan() -> Check<RecoveryArtifactWorkflow> {
    let hex = include_str!("../../../../tests/fixtures/checkpoint/wait.hex");
    let digits: Vec<_> = hex.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let bytes = digits
        .chunks(2)
        .map(|pair| Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?))
        .collect::<Check<Vec<u8>>>()?;
    let workflow = vb_core::workflow::try_from_parts_detected(postcard::from_bytes(&bytes)?)?;
    let artifact =
        vb_storage::admission::prepare_compiled_artifact(&workflow, RuntimePolicy::Strict, &[])?;
    Ok(RecoveryArtifactWorkflow { artifact, workflow })
}

fn admitted(digest: WorkflowDigest, policy: RuntimePolicy) -> RunAdmission {
    RunAdmission::new(digest, RunId::new(77), CapabilitySet::empty(), policy)
}

#[test]
fn checkpoint_rows_require_policy_pin_and_independent_tenant() -> Check {
    let recovered = recovered_plan()?;
    let digest = recovered.artifact.digest;
    let recorded = admitted(digest, RuntimePolicy::Strict);
    let run = RunFacts {
        run: recorded.run_id(),
        admission: &recorded,
        recovered: &recovered,
        workflow_digest: recovered.workflow.digest(),
        origin: None,
        action_abis: &[],
    };
    let facts = CheckpointFacts {
        run: &run,
        tenant: None,
    };
    validate_admission_matches_rows(&recorded, &facts)?;
    for changed in [
        admitted(digest, RuntimePolicy::Journaled),
        recorded
            .clone()
            .with_policy_pin(RunPolicyPin::Pinned(digest)),
        recorded.clone().with_tenant(vb_core::ids::TenantId::new(1)),
    ] {
        if !matches!(validate_admission_matches_rows(&changed, &facts),
            Err(RuntimeError::Recovery { error }) if error == "retry timer: checkpoint admission differs from durable admission")
        {
            return Err("changed admission was not rejected against the durable rows".into());
        }
    }
    Ok(())
}

#[test]
fn checkpoint_derived_authority_requires_compatibility_for_durable_policies() -> Check {
    let artifact = recovered_plan()?.artifact;
    let decision = crate::admission::check_artifact_ir_version(&artifact)
        .map_err(|_| "fixture compatibility")?;
    for policy in [RuntimePolicy::Strict, RuntimePolicy::Journaled] {
        let bare = admitted(artifact.digest, policy);
        if !matches!(validate_derived_admission(&bare, &artifact),
            Err(RuntimeError::Recovery { error }) if error == "retry timer: checkpoint derived admission authority differs from artifact")
        {
            return Err("missing compatibility was not rejected".into());
        }
        validate_derived_admission(&bare.with_ir_compat_decision(decision), &artifact)?;
    }
    validate_derived_admission(
        &admitted(artifact.digest, RuntimePolicy::Relaxed),
        &artifact,
    )?;
    Ok(())
}

#[test]
fn wrong_attestation_precedes_an_unreadable_artifact_version() -> Check {
    let mut artifact = recovered_plan()?.artifact;
    artifact.artifact_version = vb_storage::compat::SchemaVersion::new(u16::MAX, 0, 0);
    let wrong = RunAdmission::with_idempotency_evidence(
        artifact.digest,
        RunId::new(77),
        CapabilitySet::empty(),
        RuntimePolicy::Strict,
        Box::from([vb_core::ActionId::new(42)]),
    );
    let missing = admitted(artifact.digest, RuntimePolicy::Strict);
    for (admission, reason) in [
        (
            wrong,
            "retry timer: checkpoint derived admission authority differs from artifact",
        ),
        (missing, "retry timer: artifact compatibility decision"),
    ] {
        if !matches!(validate_derived_admission(&admission, &artifact),
            Err(RuntimeError::Recovery { error }) if error == reason)
        {
            return Err("wrong artifact evidence rejection precedence".into());
        }
    }
    validate_derived_admission(
        &admitted(artifact.digest, RuntimePolicy::Relaxed),
        &artifact,
    )?;
    Ok(())
}
