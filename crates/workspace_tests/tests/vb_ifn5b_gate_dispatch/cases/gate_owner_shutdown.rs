use super::*;
use vb_runtime::RuntimeError;
use velvet_ballistics_workspace_tests::ensure;

fn owner(
    journal: Arc<FjallJournal>,
    catalog: &ExecutorCatalog,
) -> Result<Runtime, Box<dyn std::error::Error>> {
    let storage =
        StorageRuntimeJournal::shared_strict_with_catalog(journal, Arc::new(catalog.clone()));
    let mut config = crate::common::runtime_fixture::strict_config();
    config.step_budget_per_tick = 1;
    let mut runtime = Runtime::new(std::num::NonZeroUsize::MIN, config, storage)?;
    runtime.configure_live_policy(
        PolicyDigest::from_bytes([4; 32]),
        PolicyRule {
            action: ActionId::new(1),
            code: DecisionCode::Allowed,
        },
    )?;
    Ok(runtime)
}

fn activate(
    journal: &Arc<FjallJournal>,
    catalog: &ExecutorCatalog,
    run: RunId,
) -> Result<(Runtime, vb_storage::AcceptedArtifact), Box<dyn std::error::Error>> {
    let workflow = workflow()?;
    let contract = contract()?;
    let pack = catalog.register_pack(&contract, scope(), RecoveryClass::ReconcileReceipt)?;
    let artifact = catalog.submit_artifact(
        journal,
        &workflow,
        RuntimePolicy::Strict,
        &[preceding_contract()?, contract],
        &[pack],
    )?;
    let source = owned_submission::commit(journal, catalog, &workflow, &artifact, run)?;
    let artifact = crate::issued_run_artifact::read(journal, run, &artifact)?;
    let mut runtime = owner(journal.clone(), catalog)?;
    runtime.activate_owned_submission(run, source)?;
    runtime.tick_all()?;
    Ok((runtime, artifact))
}

#[test]
fn recovered_open_gate_blocks_resume_and_cancel_abandons_original_ticket_once() -> TestResult {
    let dir = storage_dir()?;
    let run = RunId::new(11_821);
    let gate = GateId::new(821);
    let catalog = ExecutorCatalog::run_registered_conformance()?;
    let journal = Arc::new(FjallJournal::open(&dir, None)?);
    let (mut runtime, artifact) = activate(&journal, &catalog, run)?;
    let (ticket, _) = open_for_pending(&mut runtime, &journal, run, &artifact, gate)?;
    let prefix = journal.events_for_run_full(run)?;
    ensure!(
        matches!(prefix.last(), Some(JournalEvent::GateOpenedBoundEvent { gate: open, .. }) if open.gate.id == gate)
    )?;
    try_assert_eq!(
        runtime
            .shutdown_graceful()?
            .remaining()
            .pending_action_count(),
        1
    )?;
    drop(runtime);
    drop(journal);

    let journal = Arc::new(FjallJournal::open(&dir, None)?);
    let mut runtime = owner(journal.clone(), &catalog)?;
    runtime.recover_and_resume(run)?;
    runtime.tick_all()?;
    let step = u64::from(ticket.step.get());
    try_assert_eq!(
        runtime.lookup_pending_action_ticket(run, step),
        Some(ticket)
    )?;
    runtime.resume_run(run)?;
    try_assert_eq!(
        runtime.tick_all(),
        Err(RuntimeError::GateOpenBlocksResume { run, gate })
    )?;
    try_assert_eq!(
        runtime.fail_action(ticket, vb_core::ActionFailureCode::Timeout.into()),
        Err(RuntimeError::GateOpenBlocksResume { run, gate })
    )?;
    try_assert_eq!(runtime.tick_all(), Ok(true))?;
    try_assert_eq!(journal.events_for_run_full(run)?, prefix)?;
    try_assert_eq!(
        runtime.lookup_pending_action_ticket(run, step),
        Some(ticket)
    )?;
    for _ in 0..2 {
        runtime.cancel_run(run)?;
        runtime.tick_all()?;
    }
    let events = journal.events_for_run_full(run)?;
    ensure!(events.starts_with(&prefix))?;
    ensure!(matches!(events.get(prefix.len()..), Some([
        JournalEvent::ActionAbandoned { ticket: abandoned, .. },
        JournalEvent::RunCancelled { run: cancelled, attempt, .. },
    ]) if *abandoned == ticket && *cancelled == run && *attempt == ticket.run_attempt))?;
    try_assert_eq!(runtime.lookup_pending_action_ticket(run, step), None)?;
    Ok(())
}

#[test]
fn stopped_owner_refuses_valid_registered_grant_without_policy_effect_or_receipt() -> TestResult {
    let dir = storage_dir()?;
    let run = RunId::new(11_822);
    let catalog = ExecutorCatalog::run_registered_conformance()?;
    let journal = Arc::new(FjallJournal::open(&dir, None)?);
    let (mut runtime, artifact) = activate(&journal, &catalog, run)?;
    let approval = approval_for(
        &mut runtime,
        &journal,
        run,
        &artifact,
        GateId::new(822),
        GateDecision::Approve,
    )?;
    let ticket = pending_ticket(&mut runtime, run)?;
    let register = catalog.issue_register_grant(&artifact, ticket, scope())?;
    let params = gate_cold_recovery::scoped_params(ticket.action, approval.digest)?;
    let scoped =
        catalog.issue_scoped_grant_for_bound_gate(&artifact, &register, params, &approval)?;
    let dispatch = gate_cold_recovery::dispatch_context(&artifact, ticket)?;
    scoped.verify_for_execute(&dispatch, &[])?;
    let mut adapter = FjallRegister::open(&dir.join("register"), 8)?;
    try_assert_eq!(
        runtime
            .shutdown_graceful()?
            .remaining()
            .pending_action_count(),
        1
    )?;
    let before = DispatchSnapshot {
        run,
        ticket,
        events: journal.events_for_run_full(run)?,
    };
    let refused = runtime.execute_registered_action(
        &mut adapter,
        run,
        u64::from(ticket.step.get()),
        &register,
        vb_core::ScopedDispatch {
            gate_approval: Some(&approval),
            ..vb_core::ScopedDispatch::new(&scoped, &dispatch, &[])
        },
    );
    ensure!(matches!(
        refused,
        Err(RegisteredExecutionError::Runtime(
            RuntimeError::ShutdownInProgress
        ))
    ))?;
    assert_no_effect(&adapter, &mut runtime, &journal, &before)?;
    ensure!(matches!(
        adapter.reconcile(&register, ticket, 42),
        Err(ExecutorError::ReceiptMissing)
    ))?;
    Ok(())
}

#[test]
fn recovery_rejects_open_gate_for_another_action_without_publishing_ticket() -> TestResult {
    let dir = storage_dir()?;
    let run = RunId::new(11_823);
    let catalog = ExecutorCatalog::run_registered_conformance()?;
    let journal = Arc::new(FjallJournal::open(&dir, None)?);
    let (mut runtime, artifact) = activate(&journal, &catalog, run)?;
    let ticket = pending_ticket(&mut runtime, run)?;
    let mut gate = gate_for(&journal, run, &artifact, GateId::new(823))?;
    gate.gate.action = ActionId::new(2);
    let seq = journal
        .events_for_run_full(run)?
        .last()
        .ok_or("missing schedule")?
        .seq()
        .get()
        .checked_add(1)
        .ok_or("sequence exhausted")?;
    let _report = runtime.shutdown_graceful()?;
    drop(runtime);
    journal.append_strict(&JournalEvent::GateOpenedBoundEvent {
        run,
        seq: vb_storage::EventSeq::new(seq),
        gate,
        opened_at_ms: wall_now_ms()?,
        requester: person("requester")?,
    })?;
    let prefix = journal.events_for_run_full(run)?;
    let mut runtime = owner(journal.clone(), &catalog)?;
    runtime.recover_and_resume(run)?;
    try_assert_eq!(
        runtime.tick_all(),
        Err(RuntimeError::Recovery {
            error: "recovered run has both an open gate and a suspended boundary".to_owned(),
        })
    )?;
    try_assert_eq!(
        runtime.inspect_run_state(run),
        Err(RuntimeError::RunNotFound)
    )?;
    try_assert_eq!(
        runtime.lookup_pending_action_ticket(run, u64::from(ticket.step.get())),
        None
    )?;
    try_assert_eq!(journal.events_for_run_full(run)?, prefix)?;
    Ok(())
}
