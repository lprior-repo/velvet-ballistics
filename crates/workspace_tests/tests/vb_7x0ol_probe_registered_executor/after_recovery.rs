use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use super::*;

/// The same registered action in two steps, the second fed by the first.
fn two_actions_workflow() -> Result<CompiledWorkflow, String> {
    let mut parts = action_then_finish_workflow()?.to_parts();
    let act = |step: u16| {
        node(
            step,
            Some(step.saturating_add(1)),
            Some(step.saturating_add(1)),
            CompiledNodeKind::Do {
                action: ActionId::new(0),
                input: SlotIdx::new(step),
            },
        )
    };
    let finish = CompiledNodeKind::Finish {
        result: SlotIdx::new(2),
    };
    parts.nodes = Box::from([act(0), act(1), node(2, None, None, finish)]);
    parts.slot_count = 3;
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    let bytes = postcard::to_allocvec(&parts).map_err(|error| error.to_string())?;
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&bytes).into());
    CompiledWorkflow::try_from_parts(parts).map_err(|error| error.to_string())
}

struct Server {
    journal: Arc<FjallJournal>,
    runtime: Runtime,
    register: FjallRegister,
}

fn open(
    dir: &std::path::Path,
    catalog: &ExecutorCatalog,
) -> Result<Server, Box<dyn std::error::Error>> {
    let journal = Arc::new(FjallJournal::open(dir, Some(FjallConfig::default()))?);
    let storage = StorageRuntimeJournal::shared_strict_with_catalog(
        Arc::clone(&journal),
        Arc::new(catalog.clone()),
    );
    let mut runtime = Runtime::new(shard_count(1)?, strict_config(), storage)?;
    runtime.configure_live_policy(
        PolicyDigest::from_bytes([0x5au8; 32]),
        PolicyRule {
            action: ActionId::new(0),
            code: DecisionCode::Allowed,
        },
    )?;
    let register = FjallRegister::open(&dir.join("register"), 8)?;
    Ok(Server {
        journal,
        runtime,
        register,
    })
}

type Grants = (
    vb_storage::executor::RegisterGrant,
    ScopedGrant,
    GrantDispatchContext,
);

impl Server {
    fn grants(
        &self,
        catalog: &ExecutorCatalog,
        artifact: &vb_storage::AcceptedArtifact,
        run: RunId,
        step: u64,
    ) -> Result<Grants, Box<dyn std::error::Error>> {
        let ticket = self
            .runtime
            .lookup_pending_action_ticket(run, step)
            .ok_or("no action is waiting")?;
        let grant = catalog.issue_register_grant(artifact, ticket, scope())?;
        let id = u8::try_from(step)?.saturating_add(40);
        let (scoped, dispatch) = scoped_grant_fixture::issue_scoped(
            catalog,
            artifact,
            &grant,
            ticket,
            scope(),
            id.into(),
        )?;
        Ok((grant, scoped, dispatch))
    }
}

/// A restart bars only the call that waited then. It may have run already, so it is
/// reconciled. The next action of the run is a new call and has to be executed.
#[test]
fn the_action_after_a_reconciled_one_is_executed() -> TestResult {
    let dir = tempfile::tempdir()?;
    let run = RunId::new(8_301);
    let action = ActionId::new(0);
    let workflow = two_actions_workflow()?;
    let contract = external_contract(action)?;
    let catalog = ExecutorCatalog::run_registered_conformance()?;
    let pack = catalog.register_pack(&contract, scope(), RecoveryClass::ReconcileReceipt)?;
    let mut server = open(dir.path(), &catalog)?;
    let artifact = catalog.submit_artifact(
        &server.journal,
        &workflow,
        RuntimePolicy::Strict,
        std::slice::from_ref(&contract),
        &[pack],
    )?;
    server
        .runtime
        .submit_direct_with_inputs_grants_and_contracts(
            run,
            workflow,
            Box::from([(SlotIdx::ZERO, SlotValue::I64(42))]),
            action_grants(action),
            Box::from([contract]),
        )?;
    server.runtime.tick_all()?;
    let (grant, scoped, dispatch) = server.grants(&catalog, &artifact, run, 0)?;
    server.runtime.execute_registered_action(
        &mut server.register,
        run,
        0,
        &grant,
        vb_core::ScopedDispatch::new(&scoped, &dispatch, &[]),
    )?;
    drop(server);

    let mut server = open(dir.path(), &catalog)?;
    server.runtime.recover_and_resume(run)?;
    server.runtime.tick_all()?;
    let (grant, scoped, dispatch) = server.grants(&catalog, &artifact, run, 0)?;
    let barred = server.runtime.execute_registered_action(
        &mut server.register,
        run,
        0,
        &grant,
        vb_core::ScopedDispatch::new(&scoped, &dispatch, &[]),
    );
    ensure!(
        barred.is_err(),
        "a call from before the restart may not run again"
    )?;
    server.runtime.reconcile_registered_action(
        &mut server.register,
        run,
        0,
        &grant,
        &scoped,
        &dispatch,
    )?;
    server.runtime.tick_all()?;
    server.runtime.tick_all()?;

    let (grant, scoped, dispatch) = server.grants(&catalog, &artifact, run, 1)?;
    server.runtime.execute_registered_action(
        &mut server.register,
        run,
        1,
        &grant,
        vb_core::ScopedDispatch::new(&scoped, &dispatch, &[]),
    )?;
    try_assert_eq!(server.register.effect_count()?, 2)?;
    server.runtime.tick_all()?;
    server.runtime.tick_all()?;
    ensure!(
        server
            .journal
            .events_for_run_full(run)?
            .iter()
            .any(|event| matches!(event, vb_storage::JournalEvent::RunFinished { .. })),
        "the run ends after its second action"
    )?;
    Ok(())
}

/// The call that waited at the restart is tried again after a delay. The worker
/// reported a timeout, so nobody knows whether the first try took effect: the
/// next try is looked up as well, it is not made.
#[test]
fn a_delayed_try_of_a_barred_call_stays_barred() -> TestResult {
    let dir = tempfile::tempdir()?;
    let run = RunId::new(8_302);
    let action = ActionId::new(0);
    let mut parts = two_actions_workflow()?.to_parts();
    let first = parts.nodes.first_mut().ok_or("no first step")?;
    first.retry = Some(vb_core::workflow::CompiledRetryPolicy {
        max_attempts: 3,
        delay_ms: 50,
    });
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    let bytes = postcard::to_allocvec(&parts)?;
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&bytes).into());
    let workflow = CompiledWorkflow::try_from_parts(parts)?;
    let contract = external_contract(action)?;
    let catalog = ExecutorCatalog::run_registered_conformance()?;
    let pack = catalog.register_pack(&contract, scope(), RecoveryClass::ReconcileReceipt)?;
    let mut server = open(dir.path(), &catalog)?;
    let artifact = catalog.submit_artifact(
        &server.journal,
        &workflow,
        RuntimePolicy::Strict,
        std::slice::from_ref(&contract),
        &[pack],
    )?;
    server
        .runtime
        .submit_direct_with_inputs_grants_and_contracts(
            run,
            workflow,
            Box::from([(SlotIdx::ZERO, SlotValue::I64(42))]),
            action_grants(action),
            Box::from([contract]),
        )?;
    server.runtime.tick_all()?;
    drop(server);

    let mut server = open(dir.path(), &catalog)?;
    server.runtime.recover_and_resume(run)?;
    server.runtime.tick_all()?;
    let ticket = server
        .runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or("the call does not wait after the restart")?;
    server.runtime.fail_action(
        ticket,
        vb_core::action::ActionFailure {
            code: vb_core::action::ActionFailureCode::Timeout,
            detail: None,
            retry_policy: vb_core::action::RetryPolicy::Retryable,
            encoded_len: 0,
            taint: vb_core::value::Taint::Clean,
        },
    )?;
    let started = std::time::Instant::now();
    loop {
        server.runtime.tick_all()?;
        let waiting = server.runtime.lookup_pending_action_ticket(run, 0);
        if waiting.is_some_and(|next| next.attempt == 2) {
            break;
        }
        ensure!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "the second try never started"
        )?;
    }
    let (grant, scoped, dispatch) = server.grants(&catalog, &artifact, run, 0)?;
    let barred = server.runtime.execute_registered_action(
        &mut server.register,
        run,
        0,
        &grant,
        vb_core::ScopedDispatch::new(&scoped, &dispatch, &[]),
    );
    ensure!(barred.is_err(), "a try of a barred call was made")?;
    try_assert_eq!(server.register.effect_count()?, 0)?;
    Ok(())
}
