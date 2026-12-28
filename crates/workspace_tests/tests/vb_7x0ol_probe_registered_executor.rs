#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

#[path = "vb_7x0ol_probe_registered_executor/after_recovery.rs"]
mod after_recovery;

#[path = "vb_7x0ol_probe_registered_executor/policy_dispatch.rs"]
mod policy_dispatch;

#[path = "vb_7x0ol_probe_registered_executor/retained_taxonomy.rs"]
mod retained_taxonomy;

#[path = "vb_7x0ol_probe_registered_executor/runtime_parity.rs"]
mod runtime_parity;

#[path = "vb_hk1j8_fixture/scoped_grant_fixture.rs"]
mod scoped_grant_fixture;

use std::sync::Arc;

use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
use vb_core::action_pack::{CapabilityScopeSpec, RecoveryClass};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::policy::{DecisionCode, PolicyDigest, PolicyRule, RuntimePolicy};
use vb_core::value::SlotValue;
use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts};
use vb_core::{GrantDispatchContext, ScopedGrant};
use vb_runtime::journal::StorageRuntimeJournal;
use vb_runtime::runtime::Runtime;
use vb_storage::executor::{ExecutorCatalog, ExecutorError, FjallRegister};
use vb_storage::{FjallConfig, FjallJournal};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[path = "common/mod.rs"]
mod common;

use common::runtime_fixture::{shard_count, strict_config};
use common::workflow_fixture::node;

fn action_then_finish_workflow() -> Result<CompiledWorkflow, String> {
    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([vb_core::workflow::CompiledInputSlot {
            slot: SlotIdx::ZERO,
            kind: vb_core::workflow::InputSlotKind::Any,
            constraint: vb_core::workflow::CompiledInputConstraint::required(),
        }]),
        name: Box::from("vb_7x0ol_probe_registered_executor"),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: Box::from([
            node(
                0,
                Some(1),
                Some(1),
                CompiledNodeKind::Do {
                    action: ActionId::new(0),
                    input: SlotIdx::ZERO,
                },
            ),
            node(
                1,
                None,
                None,
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(1),
                },
            ),
        ]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
    };
    let hash_bytes = postcard::to_allocvec(&parts).map_err(|err| err.to_string())?;
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&hash_bytes).into());
    CompiledWorkflow::try_from_parts(parts).map_err(|err| err.to_string())
}

fn external_contract(action: ActionId) -> Result<ActionContract, Box<dyn std::error::Error>> {
    Ok(ActionContract {
        id: action,
        name: ActionName::new("vb_7x0ol_registered_action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 64,
        max_output_bytes: 64,
        timeout_ms: 1000,
        idempotency: Idempotency::IdempotentExternal,
        side_effect: SideEffect::Writes,
        retry_safety: RetrySafety::KeyRequired,
        required_capabilities: Box::new([Capability::new("velvet.register.write".into(), action)]),
    })
}

fn scope() -> CapabilityScopeSpec {
    CapabilityScopeSpec {
        namespace: 15,
        key: 29,
    }
}

fn action_grants(action: ActionId) -> CapabilitySet {
    CapabilitySet::from_grants(Box::from([Capability::new(
        "velvet.register.write".into(),
        action,
    )]))
}

#[test]
fn execute_registered_action_commits_one_effect_and_completes_run() -> TestResult {
    let dir = tempfile::tempdir()?;
    let run = RunId::new(8_101);
    let action = ActionId::new(0);
    let workflow = action_then_finish_workflow()?;
    let contract = external_contract(action)?;
    let catalog = ExecutorCatalog::run_registered_conformance()?;
    let pack = catalog.register_pack(&contract, scope(), RecoveryClass::ReconcileReceipt)?;

    let journal = Arc::new(FjallJournal::open(
        dir.path(),
        Some(FjallConfig::default()),
    )?);
    let artifact = catalog.submit_artifact(
        &journal,
        &workflow,
        RuntimePolicy::Strict,
        std::slice::from_ref(&contract),
        &[pack],
    )?;

    let storage = StorageRuntimeJournal::shared_strict_with_catalog(
        journal.clone(),
        Arc::new(catalog.clone()),
    );
    let mut runtime = Runtime::new(shard_count(1)?, strict_config(), storage)?;

    let allowed_digest = PolicyDigest::from_bytes([0x11u8; 32]);
    runtime.configure_live_policy(
        allowed_digest,
        PolicyRule {
            action,
            code: DecisionCode::Allowed,
        },
    )?;

    runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(42))]),
        action_grants(action),
        Box::from([contract]),
    )?;
    runtime.tick_all()?;

    let ticket = runtime
        .lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get()))
        .ok_or("expected pending action ticket")?;
    let grant = catalog.issue_register_grant(&artifact, ticket, scope())?;
    let (scoped, dispatch) =
        scoped_grant_fixture::issue_scoped(&catalog, &artifact, &grant, ticket, scope(), 1)?;

    let register_path = dir.path().join("register");
    let mut adapter = FjallRegister::open(&register_path, 8)?;
    let receipt = runtime.execute_registered_action(
        &mut adapter,
        run,
        u64::from(StepIdx::ZERO.get()),
        &grant,
        vb_core::ScopedDispatch::new(&scoped, &dispatch, &[]),
    )?;

    try_assert_eq!(receipt.value(), 42)?;
    try_assert_eq!(adapter.effect_count()?, 1)?;
    try_assert_eq!(adapter.value(scope())?, Some(42))?;

    runtime.tick_all()?;
    ensure!(
        runtime
            .lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get()))
            .is_none(),
        "pending action must be consumed after registered completion"
    )?;
    Ok(())
}

#[test]
fn reconcile_registered_action_reads_receipt_without_new_effect() -> TestResult {
    let dir = tempfile::tempdir()?;
    let run = RunId::new(8_102);
    let action = ActionId::new(0);
    let workflow = action_then_finish_workflow()?;
    let contract = external_contract(action)?;
    let catalog = ExecutorCatalog::run_registered_conformance()?;
    let pack = catalog.register_pack(&contract, scope(), RecoveryClass::ReconcileReceipt)?;

    let journal = Arc::new(FjallJournal::open(
        dir.path(),
        Some(FjallConfig::default()),
    )?);
    let artifact = catalog.submit_artifact(
        &journal,
        &workflow,
        RuntimePolicy::Strict,
        std::slice::from_ref(&contract),
        &[pack],
    )?;

    let storage = StorageRuntimeJournal::shared_strict_with_catalog(
        journal.clone(),
        Arc::new(catalog.clone()),
    );
    let mut runtime = Runtime::new(shard_count(1)?, strict_config(), storage)?;

    let allowed_digest = PolicyDigest::from_bytes([0x12u8; 32]);
    runtime.configure_live_policy(
        allowed_digest,
        PolicyRule {
            action,
            code: DecisionCode::Allowed,
        },
    )?;

    runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(7))]),
        action_grants(action),
        Box::from([contract]),
    )?;
    runtime.tick_all()?;

    let ticket = runtime
        .lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get()))
        .ok_or("expected pending action ticket")?;
    let grant = catalog.issue_register_grant(&artifact, ticket, scope())?;
    let (scoped, dispatch) =
        scoped_grant_fixture::issue_scoped(&catalog, &artifact, &grant, ticket, scope(), 2)?;

    let register_path = dir.path().join("register");
    let mut adapter = FjallRegister::open(&register_path, 8)?;
    let first = runtime.execute_registered_action(
        &mut adapter,
        run,
        u64::from(StepIdx::ZERO.get()),
        &grant,
        vb_core::ScopedDispatch::new(&scoped, &dispatch, &[]),
    )?;
    try_assert_eq!(adapter.effect_count()?, 1)?;

    let reconciled = runtime.reconcile_registered_action(
        &mut adapter,
        run,
        u64::from(StepIdx::ZERO.get()),
        &grant,
        &scoped,
        &dispatch,
    )?;
    try_assert_eq!(reconciled, first)?;
    try_assert_eq!(
        adapter.effect_count()?,
        1,
        "reconcile must never add an effect"
    )?;

    let second = catalog.issue_register_grant(&artifact, ticket, scope())?;
    let fresh_path = dir.path().join("register_fresh");
    let mut fresh = FjallRegister::open(&fresh_path, 8)?;
    let missing = fresh.reconcile(&second, ticket, 7);
    ensure!(matches!(missing, Err(ExecutorError::ReceiptMissing)))?;
    Ok(())
}

#[test]
fn execute_registered_action_rejects_mismatched_grant_artifact() -> TestResult {
    let dir = tempfile::tempdir()?;
    let run = RunId::new(8_103);
    let action = ActionId::new(0);
    let workflow = action_then_finish_workflow()?;
    let contract = external_contract(action)?;
    let catalog = ExecutorCatalog::run_registered_conformance()?;
    let pack = catalog.register_pack(&contract, scope(), RecoveryClass::ReconcileReceipt)?;

    let journal = Arc::new(FjallJournal::open(
        dir.path(),
        Some(FjallConfig::default()),
    )?);
    let _artifact = catalog.submit_artifact(
        &journal,
        &workflow,
        RuntimePolicy::Strict,
        std::slice::from_ref(&contract),
        &[pack],
    )?;

    let storage = StorageRuntimeJournal::shared_strict_with_catalog(
        journal.clone(),
        Arc::new(catalog.clone()),
    );
    let mut runtime = Runtime::new(shard_count(1)?, strict_config(), storage)?;
    runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(3))]),
        action_grants(action),
        Box::from([contract]),
    )?;
    runtime.tick_all()?;

    let ticket = runtime
        .lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get()))
        .ok_or("expected pending action ticket")?;

    let other_contract = external_contract(ActionId::new(0))?;
    let mut divergent = other_contract;
    divergent.max_output_bytes = 65;
    let other_pack = catalog.register_pack(&divergent, scope(), RecoveryClass::ReconcileReceipt)?;
    let other_workflow = action_then_finish_workflow()?;
    let other_artifact = catalog.submit_artifact(
        &journal,
        &other_workflow,
        RuntimePolicy::Strict,
        &[divergent],
        &[other_pack],
    )?;
    let forged_grant = catalog.issue_register_grant(&other_artifact, ticket, scope())?;
    let (forged_scoped, forged_dispatch) = scoped_grant_fixture::issue_scoped(
        &catalog,
        &other_artifact,
        &forged_grant,
        ticket,
        scope(),
        3,
    )?;

    runtime.configure_live_policy(
        vb_core::policy::PolicyDigest::from_bytes([0x7au8; 32]),
        vb_core::policy::PolicyRule {
            action,
            code: vb_core::policy::DecisionCode::Allowed,
        },
    )?;

    let register_path = dir.path().join("register");
    let mut adapter = FjallRegister::open(&register_path, 8)?;
    let result = runtime.execute_registered_action(
        &mut adapter,
        run,
        u64::from(StepIdx::ZERO.get()),
        &forged_grant,
        vb_core::ScopedDispatch::new(&forged_scoped, &forged_dispatch, &[]),
    );
    ensure!(matches!(
        result,
        Err(vb_runtime::runtime::RegisteredExecutionError::Executor(
            ExecutorError::Unauthorized
        ))
    ))?;
    try_assert_eq!(
        adapter.effect_count()?,
        0,
        "rejected grant must not write an effect"
    )?;
    Ok(())
}

fn submit_and_reach_pending(
    dir: &std::path::Path,
    journal: &Arc<FjallJournal>,
    catalog: &ExecutorCatalog,
    run: RunId,
    action: ActionId,
    recovery: RecoveryClass,
) -> TestResult {
    let workflow = action_then_finish_workflow()?;
    let contract = external_contract(action)?;
    let pack = catalog.register_pack(&contract, scope(), recovery)?;
    let _artifact = catalog.submit_artifact(
        journal,
        &workflow,
        RuntimePolicy::Strict,
        std::slice::from_ref(&contract),
        &[pack],
    )?;
    let storage = StorageRuntimeJournal::shared_strict_with_catalog(
        journal.clone(),
        Arc::new(catalog.clone()),
    );
    let mut runtime = Runtime::new(shard_count(1)?, strict_config(), storage)?;
    runtime.configure_live_policy(
        vb_core::policy::PolicyDigest::from_bytes([0x80u8; 32]),
        vb_core::policy::PolicyRule {
            action,
            code: vb_core::policy::DecisionCode::Allowed,
        },
    )?;
    runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(9))]),
        action_grants(action),
        Box::from([contract]),
    )?;
    runtime.tick_all()?;
    ensure!(
        runtime
            .lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get()))
            .is_some(),
        "expected pending action before recovery"
    )?;
    drop(runtime);
    let _ = dir;
    Ok(())
}

#[test]
fn recovery_of_pending_registered_action_blocked_pack_rejects() -> TestResult {
    let dir = tempfile::tempdir()?;
    let run = RunId::new(8_104);
    let action = ActionId::new(0);
    let catalog = ExecutorCatalog::run_registered_conformance()?;
    let journal = Arc::new(FjallJournal::open(
        dir.path(),
        Some(FjallConfig::default()),
    )?);

    submit_and_reach_pending(
        dir.path(),
        &journal,
        &catalog,
        run,
        action,
        RecoveryClass::Blocked,
    )?;

    let storage = StorageRuntimeJournal::shared_strict_with_catalog(
        journal.clone(),
        Arc::new(catalog.clone()),
    );
    let runtime = Runtime::new(shard_count(1)?, strict_config(), storage)?;
    let result = runtime.recover_and_resume(run);
    match result {
        Err(vb_runtime::RuntimeError::RecoveryCannotResume { reason }) => {
            try_assert_eq!(reason.as_str(), "registered_recovery_blocked")?;
        }
        other => {
            return Err(format!(
                "expected RecoveryCannotResume(registered_recovery_blocked), got: {other:?}"
            )
            .into());
        }
    }
    Ok(())
}

#[test]
fn recovery_of_pending_registered_action_reconcile_pack_is_resumable() -> TestResult {
    let dir = tempfile::tempdir()?;
    let run = RunId::new(8_105);
    let action = ActionId::new(0);
    let catalog = ExecutorCatalog::run_registered_conformance()?;
    let journal = Arc::new(FjallJournal::open(
        dir.path(),
        Some(FjallConfig::default()),
    )?);

    submit_and_reach_pending(
        dir.path(),
        &journal,
        &catalog,
        run,
        action,
        RecoveryClass::ReconcileReceipt,
    )?;

    let storage = StorageRuntimeJournal::shared_strict_with_catalog(
        journal.clone(),
        Arc::new(catalog.clone()),
    );
    let runtime = Runtime::new(shard_count(1)?, strict_config(), storage)?;
    let product = runtime.recover_product(run)?;
    match product {
        vb_runtime::recovery::RuntimeRecoveryProduct::Resumable(resumable) => {
            try_assert_eq!(resumable.run_id(), run)?;
            try_assert_eq!(
                resumable.boundary_kind(),
                vb_runtime::recovery::RecoveredRunBoundaryKind::PendingAction
            )?;
        }
        other => {
            return Err(
                format!("expected Resumable pending-action product, got: {other:?}").into(),
            );
        }
    }
    Ok(())
}
