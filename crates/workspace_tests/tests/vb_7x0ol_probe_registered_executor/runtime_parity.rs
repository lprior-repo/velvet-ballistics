use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use super::*;

type FixtureResult = Result<Fixture, Box<dyn std::error::Error>>;

struct Fixture {
    dir: tempfile::TempDir,
    run: RunId,
    catalog: ExecutorCatalog,
    artifact: vb_storage::AcceptedArtifact,
    grant: vb_storage::executor::RegisterGrant,
    scoped: ScopedGrant,
    dispatch: GrantDispatchContext,
    register_path: std::path::PathBuf,
    runtime: Runtime,
    adapter: FjallRegister,
    journal: Arc<FjallJournal>,
}

fn build_fixture(run_id: u64, input: i64) -> FixtureResult {
    let dir = tempfile::tempdir()?;
    let run = RunId::new(run_id);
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
        Arc::clone(&journal),
        Arc::new(catalog.clone()),
    );
    let mut runtime = Runtime::new(shard_count(1)?, strict_config(), storage)?;
    runtime.configure_live_policy(
        PolicyDigest::from_bytes([0x5au8; 32]),
        PolicyRule {
            action,
            code: DecisionCode::Allowed,
        },
    )?;
    runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(input))]),
        action_grants(action),
        Box::from([contract]),
    )?;
    runtime.tick_all()?;
    let ticket = runtime
        .lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get()))
        .ok_or("expected pending action ticket")?;
    let grant = catalog.issue_register_grant(&artifact, ticket, scope())?;
    let (scoped, dispatch) =
        scoped_grant_fixture::issue_scoped(&catalog, &artifact, &grant, ticket, scope(), 30)?;
    let register_path = dir.path().join("register");
    let adapter = FjallRegister::open(&register_path, 8)?;
    Ok(Fixture {
        dir,
        run,
        catalog,
        artifact,
        grant,
        scoped,
        dispatch,
        register_path,
        runtime,
        adapter,
        journal,
    })
}

impl Fixture {
    fn execute(
        &mut self,
    ) -> Result<vb_storage::executor::RegisterReceipt, Box<dyn std::error::Error>> {
        Ok(self.runtime.execute_registered_action(
            &mut self.adapter,
            self.run,
            u64::from(StepIdx::ZERO.get()),
            &self.grant,
            vb_core::ScopedDispatch::new(&self.scoped, &self.dispatch, &[]),
        )?)
    }
}

#[test]
fn duplicate_runtime_dispatch_returns_same_receipt_and_one_effect() -> TestResult {
    let mut fixture = build_fixture(8_201, 42)?;
    let first = fixture.execute()?;
    let duplicate = fixture.execute()?;
    try_assert_eq!(duplicate, first)?;
    try_assert_eq!(fixture.adapter.effect_count()?, 1)?;
    try_assert_eq!(fixture.adapter.value(scope())?, Some(42))?;
    fixture.runtime.tick_all()?;
    ensure!(
        fixture
            .runtime
            .lookup_pending_action_ticket(fixture.run, u64::from(StepIdx::ZERO.get()))
            .is_none()
    )?;
    try_assert_eq!(fixture.adapter.effect_count()?, 1)?;
    Ok(())
}

#[test]
fn cold_reopen_reads_durable_receipt_without_new_effect() -> TestResult {
    let mut fixture = build_fixture(8_202, 42)?;
    let run = fixture.run;
    let original = fixture
        .runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or("no live ticket")?;
    let prefix = fixture.journal.events_for_run_full(run)?;
    let mut expected = include_str!("../../../vb_runtime/tests/fixtures/registered_delivery.txt")
        .lines()
        .filter(|line| line.starts_with("Cold|"))
        .enumerate();
    let mut observe = |op: &str,
                       runtime: &Runtime,
                       journal: &FjallJournal,
                       adapter: &FjallRegister|
     -> TestResult {
        let (index, row) = expected.next().ok_or("missing registered crash cut")?;
        let events = journal.events_for_run_full(run)?;
        let records = events
            .strip_prefix(prefix.as_slice())
            .ok_or("history rewritten")?
            .iter()
            .map(|event| format!("{:?}", event.record_kind()))
            .collect::<Vec<_>>()
            .join(",");
        let live = runtime.lookup_pending_action_ticket(run, 0);
        if let Some(ticket) = live {
            try_assert_eq!(ticket, original)?;
        }
        let actual = format!(
            "Cold|{:02}|{op}|{}|{}|{}|{records}",
            index + 1,
            adapter.effect_count()?,
            runtime.shard_status(0)?.command_queue_depth,
            u8::from(live.is_some())
        );
        try_assert_eq!(actual.as_str(), row)?;
        try_assert_eq!(adapter.value(scope())?, Some(42))?;
        Ok(())
    };
    let first = fixture.execute()?;
    observe(
        "Execute",
        &fixture.runtime,
        &fixture.journal,
        &fixture.adapter,
    )?;
    let Fixture {
        dir,
        run,
        catalog,
        artifact,
        register_path,
        runtime,
        adapter,
        journal,
        ..
    } = fixture;
    drop(runtime);
    drop(adapter);
    drop(journal);
    for interrupt_after in ["Recover", "Restore", "Reconcile", "Commit"] {
        let journal = Arc::new(FjallJournal::open(
            dir.path(),
            Some(FjallConfig::default()),
        )?);
        let storage = StorageRuntimeJournal::shared_strict_with_catalog(
            Arc::clone(&journal),
            Arc::new(catalog.clone()),
        );
        let mut runtime = Runtime::new(shard_count(1)?, strict_config(), storage)?;
        let mut adapter = FjallRegister::open(&register_path, 8)?;
        observe("Reopen", &runtime, &journal, &adapter)?;
        runtime.recover_and_resume(run)?;
        observe("Recover", &runtime, &journal, &adapter)?;
        if interrupt_after == "Recover" {
            continue;
        }
        runtime.tick_all()?;
        observe("Restore", &runtime, &journal, &adapter)?;
        if interrupt_after == "Restore" {
            continue;
        }
        let ticket = runtime
            .lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get()))
            .ok_or("expected pending action after cold recovery")?;
        ensure!(
            runtime.inspect_run_state(run)?.admission.is_some(),
            "cold recovery must restore the admitted artifact pin"
        )?;
        let grant = catalog.issue_register_grant(&artifact, ticket, scope())?;
        let (scoped, dispatch) =
            scoped_grant_fixture::issue_scoped(&catalog, &artifact, &grant, ticket, scope(), 31)?;
        let reconciled = runtime.reconcile_registered_action(
            &mut adapter,
            run,
            0,
            &grant,
            &scoped,
            &dispatch,
        )?;
        try_assert_eq!(&reconciled, &first)?;
        observe("Reconcile", &runtime, &journal, &adapter)?;
        if interrupt_after == "Reconcile" {
            continue;
        }
        runtime.tick_all()?;
        observe("Commit", &runtime, &journal, &adapter)?;
    }
    ensure!(expected.next().is_none())?;
    Ok(())
}

fn open_runtime(
    dir: &std::path::Path,
    catalog: &ExecutorCatalog,
) -> Result<(Arc<FjallJournal>, Runtime), Box<dyn std::error::Error>> {
    let journal = Arc::new(FjallJournal::open(dir, Some(FjallConfig::default()))?);
    let storage = StorageRuntimeJournal::shared_strict_with_catalog(
        Arc::clone(&journal),
        Arc::new(catalog.clone()),
    );
    let runtime = Runtime::new(shard_count(1)?, strict_config(), storage)?;
    Ok((journal, runtime))
}

/// Runs the `Lost|` rows: the register is full, so the decision is in the journal
/// and the effect is not. The other effect in the register belongs to another run.
#[test]
fn a_decision_without_its_effect_is_never_done_after_a_restart() -> TestResult {
    let mut other = build_fixture(8_203, 7)?;
    other.adapter = FjallRegister::open(&other.dir.path().join("full"), 1)?;
    other.execute()?;
    let mut adapter = other.adapter;

    let fixture = build_fixture(8_204, 42)?;
    let run = fixture.run;
    let original = fixture
        .runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or("no live ticket")?;
    let prefix = fixture.journal.events_for_run_full(run)?;
    let (scoped, dispatch) = scoped_grant_fixture::issue_scoped(
        &fixture.catalog,
        &fixture.artifact,
        &fixture.grant,
        original,
        scope(),
        32,
    )?;
    let (dir, catalog, grant) = (fixture.dir, fixture.catalog, fixture.grant);
    let mut server = Some((fixture.journal, fixture.runtime));
    let rows = include_str!("../../../vb_runtime/tests/fixtures/registered_delivery.txt");
    let mut walked = 0;
    for row in rows.lines().filter(|line| line.starts_with("Lost|")) {
        let op = row.split('|').nth(2).ok_or("operation")?;
        if op == "Reopen" {
            drop(server.take());
            server = Some(open_runtime(dir.path(), &catalog)?);
        }
        let (journal, runtime) = server.as_mut().ok_or("server")?;
        match op {
            "Reopen" => {}
            "Recover" => runtime.recover_and_resume(run)?,
            "Restore" => try_assert_eq!(runtime.tick_all(), Ok(true))?,
            "Cancel" => {
                runtime.cancel_run(run)?;
                try_assert_eq!(runtime.tick_all(), Ok(true))?;
            }
            "Decided" | "Barred" => {
                let refused = runtime.execute_registered_action(
                    &mut adapter,
                    run,
                    0,
                    &grant,
                    vb_core::ScopedDispatch::new(&scoped, &dispatch, &[]),
                );
                ensure!(matches!(
                    (op, refused),
                    (
                        "Decided",
                        Err(vb_runtime::runtime::RegisteredExecutionError::Executor(
                            ExecutorError::Capacity
                        ))
                    ) | (
                        "Barred",
                        Err(vb_runtime::runtime::RegisteredExecutionError::Executor(
                            ExecutorError::Unauthorized
                        ))
                    )
                ))?;
            }
            "Missing" => {
                let missing = runtime.reconcile_registered_action(
                    &mut adapter,
                    run,
                    0,
                    &grant,
                    &scoped,
                    &dispatch,
                );
                ensure!(matches!(
                    missing,
                    Err(vb_runtime::runtime::RegisteredExecutionError::Executor(
                        ExecutorError::ReceiptMissing
                    ))
                ))?;
            }
            other => return Err(other.to_owned().into()),
        }
        let events = journal.events_for_run_full(run)?;
        let records = events
            .strip_prefix(prefix.as_slice())
            .ok_or("history rewritten")?
            .iter()
            .map(|event| format!("{:?}", event.record_kind()))
            .collect::<Vec<_>>()
            .join(",");
        let live = runtime.lookup_pending_action_ticket(run, 0);
        if let Some(ticket) = live {
            try_assert_eq!(ticket, original)?;
        }
        walked += 1;
        let actual = format!(
            "Lost|{walked:02}|{op}|{}|{}|{}|{records}",
            adapter.effect_count()?.saturating_sub(1),
            runtime.shard_status(0)?.command_queue_depth,
            u8::from(live.is_some())
        );
        try_assert_eq!(actual.as_str(), row)?;
        try_assert_eq!(adapter.value(scope())?, Some(7))?;
    }
    try_assert_eq!(walked, 12)?;
    Ok(())
}
