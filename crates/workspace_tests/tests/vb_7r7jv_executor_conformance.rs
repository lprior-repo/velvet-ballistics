#![forbid(unsafe_code)]
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

mod artifact_evidence_support;
#[path = "vb_7r7jv_executor_conformance/conformance_helpers.rs"]
mod conformance_helpers;
use artifact_evidence_support::*;
use conformance_helpers::{first_pack, ticket};
use vb_core::action::{Idempotency, RetrySafety, SideEffect};
use vb_core::action_pack::{
    ActionPack, CapabilityScopeSpec, ExecutorVersionDigest, ManifestDigest, ReceiptSchemaDigest,
    RecoveryClass,
};
use vb_core::artifact::ArtifactEvidence;
use vb_core::{
    ActionContract, ActionId, ActionTicket, Capability, RunId, RuntimePolicy, SeqNo, StepIdx,
    WorkflowDigest,
};
use vb_storage::executor::{ExecutorCatalog, ExecutorError, FjallRegister};

type TestResult = Result<(), Box<dyn std::error::Error>>;
fn scope() -> CapabilityScopeSpec {
    CapabilityScopeSpec {
        namespace: 15,
        key: 29,
    }
}
fn external_contract() -> Result<ActionContract, Box<dyn std::error::Error>> {
    let mut contract = contract()?;
    contract.required_capabilities =
        Box::new([Capability::new("velvet.register.write".into(), contract.id)]);
    Ok(contract)
}
fn pure_contract() -> Result<ActionContract, Box<dyn std::error::Error>> {
    let mut contract = contract()?;
    contract.idempotency = Idempotency::DeterministicPure;
    contract.side_effect = SideEffect::None;
    contract.retry_safety = RetrySafety::Safe;
    contract.required_capabilities = Box::new([]);
    Ok(contract)
}

#[test]
fn registered_suite_executes_duplicate_conflicts_and_reopen() -> TestResult {
    let catalog = ExecutorCatalog::run_registered_conformance()?;
    let report = catalog.conformance().report();
    try_assert_eq!(report.first, report.duplicate)?;
    try_assert_eq!(report.first, report.reopened)?;
    try_assert_eq!(
        (report.effects_before_reopen, report.effects_after_reopen),
        (1, 1)
    )?;
    try_assert_eq!(report.target_after_reopen, 42)?;
    try_assert_eq!(report.checked_cases.len(), 4)?;
    let audit = postcard::to_allocvec(report)?;
    let restored: vb_storage::executor::ConformanceReport = postcard::from_bytes(&audit)?;
    try_assert_eq!(&restored, report)?;
    let fresh = ExecutorCatalog::run_registered_conformance()?;
    try_assert_eq!(fresh.conformance().digest(), catalog.conformance().digest())?;
    Ok(())
}

#[test]
fn strict_pack_requires_registered_context_and_raw_metadata_cannot_self_certify() -> TestResult {
    let catalog = ExecutorCatalog::run_registered_conformance()?;
    let contract = external_contract()?;
    let workflow = action_workflow()?;
    let pack = catalog.register_pack(&contract, scope(), RecoveryClass::ReconcileReceipt)?;
    ensure!(matches!(
        vb_storage::admission::prepare_compiled_artifact(
            &workflow,
            RuntimePolicy::Strict,
            std::slice::from_ref(&contract)
        ),
        Err(vb_storage::JournalError::MissingRequiredProofFlag {
            flag: "executor_conformance"
        })
    ))?;
    let artifact =
        catalog.prepare_artifact(&workflow, RuntimePolicy::Strict, &[contract], &[pack])?;
    ensure!(matches!(
        vb_storage::admission::verify_accepted_artifact(&artifact),
        Err(vb_storage::JournalError::ArtifactMalformed)
    ))?;
    try_assert_eq!(
        catalog.verify_artifact(&artifact, RuntimePolicy::Strict)?,
        workflow
    )?;
    let mut forged = artifact;
    let vb_core::artifact::ArtifactEvidence::Packed(evidence) = &mut forged.verification.evidence
    else {
        return Err("missing packs".into());
    };
    let first = evidence.packs.first_mut().ok_or("missing pack")?;
    first.duplicate_ticket_test = vb_core::action_pack::ConformanceReportDigest::from_digest(
        vb_core::WorkflowDigest::from_bytes([9; 32]),
    );
    rebind(&mut forged)?;
    ensure!(matches!(
        catalog.verify_artifact(&forged, RuntimePolicy::Strict),
        Err(ExecutorError::PackMismatch)
    ))?;
    Ok(())
}

#[test]
fn duplicate_and_reopen_return_one_actual_effect_and_capacity_never_evicts() -> TestResult {
    let catalog = ExecutorCatalog::run_registered_conformance()?;
    let contract = external_contract()?;
    let workflow = action_workflow()?;
    let pack = catalog.register_pack(&contract, scope(), RecoveryClass::ReconcileReceipt)?;
    let artifact =
        catalog.prepare_artifact(&workflow, RuntimePolicy::Strict, &[contract], &[pack])?;
    let grant = catalog.issue_register_grant(&artifact, ticket(1), scope())?;
    let dir = tempfile::tempdir()?;
    let first = {
        let mut adapter = FjallRegister::open(dir.path(), 2)?;
        let receipt = adapter.execute(&grant, ticket(1), 42)?;
        try_assert_eq!(adapter.execute(&grant, ticket(1), 42)?, receipt)?;
        ensure!(matches!(
            adapter.execute(&grant, ticket(1), 43),
            Err(ExecutorError::ReceiptConflict)
        ))?;
        try_assert_eq!(adapter.effect_count()?, 1)?;
        receipt
    };
    let mut adapter = FjallRegister::open(dir.path(), 2)?;
    try_assert_eq!(adapter.reconcile(&grant, ticket(1), 42)?, first)?;
    try_assert_eq!(adapter.effect_count()?, 1)?;
    try_assert_eq!(adapter.value(scope())?, Some(42))?;
    let second = catalog.issue_register_grant(&artifact, ticket(2), scope())?;
    ensure!(matches!(
        adapter.reconcile(&second, ticket(2), 43),
        Err(ExecutorError::ReceiptMissing)
    ))?;
    adapter.execute(&second, ticket(2), 43)?;
    let third = catalog.issue_register_grant(&artifact, ticket(3), scope())?;
    ensure!(matches!(
        adapter.execute(&third, ticket(3), 44),
        Err(ExecutorError::Capacity)
    ))?;
    try_assert_eq!(adapter.reconcile(&grant, ticket(1), 42)?, first)?;
    try_assert_eq!(adapter.effect_count()?, 2)?;
    try_assert_eq!(adapter.value(scope())?, Some(43))?;
    Ok(())
}

#[test]
fn recovery_axis_defaults_blocked_and_unsupported_classes_reject() -> TestResult {
    try_assert_eq!(RecoveryClass::default(), RecoveryClass::Blocked)?;
    let catalog = ExecutorCatalog::run_registered_conformance()?;
    let contract = external_contract()?;
    for recovery in [
        RecoveryClass::NoRecoveryNeeded,
        RecoveryClass::RetrySameKey,
        RecoveryClass::Compensate,
        RecoveryClass::ManualGate,
    ] {
        ensure!(matches!(
            catalog.register_pack(&contract, scope(), recovery),
            Err(ExecutorError::PackMismatch)
        ))?;
    }
    let blocked = catalog.register_pack(&contract, scope(), RecoveryClass::default())?;
    try_assert_eq!(blocked.recovery, RecoveryClass::Blocked)?;
    try_assert_eq!(
        blocked.idempotency,
        vb_core::action_pack::IdempotencyClass::KeyEnforcedByExecutor
    )?;
    Ok(())
}

#[test]
fn stored_pack_reopens_with_fresh_executed_catalog_and_exact_classification() -> TestResult {
    let catalog = ExecutorCatalog::run_registered_conformance()?;
    let contract = external_contract()?;
    let workflow = action_workflow()?;
    let pack = catalog.register_pack(&contract, scope(), RecoveryClass::ReconcileReceipt)?;
    let dir = tempfile::tempdir()?;
    let digest = {
        let journal = vb_storage::FjallJournal::open(dir.path(), None)?;
        catalog
            .submit_artifact(
                &journal,
                &workflow,
                RuntimePolicy::Strict,
                &[contract],
                std::slice::from_ref(&pack),
            )?
            .digest
    };
    let reopened = vb_storage::FjallJournal::open(dir.path(), None)?;
    let record = reopened.compiled_ir(digest)?.ok_or("artifact absent")?;
    let restored = postcard::from_bytes(&record.ir)?;
    let fresh = ExecutorCatalog::run_registered_conformance()?;
    try_assert_eq!(
        fresh.verify_artifact(&restored, RuntimePolicy::Strict)?,
        workflow
    )?;
    let vb_core::artifact::ArtifactEvidence::Packed(packed) = restored.verification.evidence else {
        return Err("missing packs".into());
    };
    try_assert_eq!(packed.packs.as_ref(), &[pack])?;
    Ok(())
}

#[test]
fn strict_pure_action_succeeds_without_external_claims() -> TestResult {
    let workflow = action_workflow()?;
    let artifact = vb_storage::admission::prepare_compiled_artifact(
        &workflow,
        RuntimePolicy::Strict,
        &[pure_contract()?],
    )?;
    try_assert_eq!(
        vb_storage::admission::verify_accepted_artifact(&artifact)?,
        workflow
    )?;
    ensure!(matches!(
        artifact.verification.evidence,
        ArtifactEvidence::Verified(_)
    ))?;
    try_assert_eq!(artifact.required_capabilities.len(), 0)?;
    Ok(())
}

#[test]
fn mismatched_executor_version_schema_manifest_and_timeout_reject() -> TestResult {
    let catalog = ExecutorCatalog::run_registered_conformance()?;
    let contract = external_contract()?;
    let workflow = action_workflow()?;
    let pack = catalog.register_pack(&contract, scope(), RecoveryClass::ReconcileReceipt)?;
    let artifact =
        catalog.prepare_artifact(&workflow, RuntimePolicy::Strict, &[contract], &[pack])?;
    let mutators: [fn(&mut ActionPack); 4] = [
        |pack| {
            pack.executor_version =
                ExecutorVersionDigest::from_digest(WorkflowDigest::from_bytes([0x11; 32]));
        },
        |pack| {
            pack.receipt_schema =
                ReceiptSchemaDigest::from_digest(WorkflowDigest::from_bytes([0x22; 32]));
        },
        |pack| {
            pack.manifest = ManifestDigest::from_digest(WorkflowDigest::from_bytes([0x33; 32]));
        },
        |pack| pack.timeout.timeout_ms = 0,
    ];
    for mutate in mutators {
        let mut forged = artifact.clone();
        mutate(first_pack(&mut forged)?);
        rebind(&mut forged)?;
        ensure!(matches!(
            catalog.verify_artifact(&forged, RuntimePolicy::Strict),
            Err(ExecutorError::PackMismatch)
        ))?;
    }
    Ok(())
}

#[test]
fn packed_artifact_with_noncurrent_evidence_schema_rejects() -> TestResult {
    let catalog = ExecutorCatalog::run_registered_conformance()?;
    let contract = external_contract()?;
    let workflow = action_workflow()?;
    let pack = catalog.register_pack(&contract, scope(), RecoveryClass::ReconcileReceipt)?;
    let mut forged =
        catalog.prepare_artifact(&workflow, RuntimePolicy::Strict, &[contract], &[pack])?;
    let ArtifactEvidence::Packed(evidence) = &mut forged.verification.evidence else {
        return Err("missing packs".into());
    };
    evidence.base.schema_version = 2;
    rebind(&mut forged)?;
    ensure!(matches!(
        catalog.verify_artifact(&forged, RuntimePolicy::Strict),
        Err(ExecutorError::Artifact(
            vb_storage::JournalError::UnsupportedSchemaVersion { version: 2 }
        ))
    ))?;
    Ok(())
}
