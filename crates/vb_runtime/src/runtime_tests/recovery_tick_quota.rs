use crate::journal::StorageRuntimeJournal;
use crate::recovery::{RecoveredRunBoundary, RecoveredTimerSuspension, RuntimeRecoveryProduct};
use crate::shard::ShardCommand;
use vb_core::ids::TenantId;
use vb_storage::{EventSeq, FjallJournal};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(253);
const PEER: RunId = RunId::new(254);
const TENANT: TenantId = TenantId::new(19);

fn server(db: &Arc<FjallJournal>) -> Check<Runtime> {
    let config = ShardConfig {
        policy: RuntimePolicy::Journaled,
        ..ShardConfig::default()
    };
    Ok(Runtime::new(
        NonZeroUsize::MIN,
        config,
        StorageRuntimeJournal::shared_strict(db.clone()),
    )?)
}

fn suspended(db: &Arc<FjallJournal>) -> Check<u64> {
    let workflow = quota_suspended_workflow()?;
    let cost = vb_core::AggregateResourceBudget::from_workflow(&workflow)?.max_cost_units;
    check_condition!(cost > 0);
    let mut contracts = crate::shard::tests::test_fixtures::contracts_through(ActionId::new(0));
    let grant = Capability::new("network".into(), ActionId::new(0));
    contracts[0].required_capabilities = Box::new([grant.clone()]);
    vb_storage::submit_artifact_with_contracts(
        db,
        &workflow,
        RuntimePolicy::Journaled,
        &contracts,
    )?;
    let mut live = server(db)?;
    for run in [RUN, PEER] {
        live.submit_direct_with_tenant_inputs_grants_and_contracts(
            run,
            workflow.clone(),
            Box::new([(SlotIdx::ZERO, SlotValue::I64(0))]),
            CapabilitySet::from_grants(Box::new([grant.clone()])),
            contracts.clone(),
            TENANT,
        )?;
        check_condition!(live.tick_all()?);
        check_condition!(live.shards[0].pending_action_get(run).is_some());
    }
    Ok(cost)
}

fn usage(runtime: &Runtime, cost: u64) -> Check {
    check_assert_eq!(runtime.global_cost_usage(), cost);
    check_assert_eq!(
        runtime
            .usage_snapshot()
            .tenants()
            .tenant_cost_usage(TENANT)?,
        cost
    );
    Ok(())
}

#[test]
fn refused_boundary_releases_only_its_own_charge() -> Check {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let cost = suspended(&db)?;
    let before = db.events_for_run_full(RUN)?;
    let mut runtime = server(&db)?;
    let RuntimeRecoveryProduct::Resumable(product) = runtime.recover_product(RUN)? else {
        return Err("not resumable".into());
    };
    let mut command = product.into_recover_command();
    // Generation is seq + 1. Restoration must refuse overflow *after* admission.
    command.boundary = RecoveredRunBoundary::from_waiting_timer(RecoveredTimerSuspension::new(
        StepIdx::ZERO,
        EventSeq::new(u64::MAX),
        None,
    ));
    runtime.shards[0].enqueue(ShardCommand::Recover {
        command: Box::new(command),
    })?;
    runtime.recover_and_resume(PEER)?;
    usage(&runtime, cost * 2)?;
    check_assert_eq!(
        runtime.shards[0].tick(),
        Err(RuntimeError::InvalidTimerFire)
    );
    usage(&runtime, cost)?;
    let shard = &runtime.shards[0];
    check_condition!(!shard.owns_run(RUN));
    check_condition!(shard.aggregate_reservation(RUN).is_none());
    check_assert_eq!(shard.command_queue_pending_for(PEER), 1);
    check_assert_eq!(db.events_for_run_full(RUN)?, before);
    check_condition!(runtime.shards[0].tick()?);
    check_condition!(runtime.shards[0].pending_action_get(PEER).is_some());
    runtime.recover_and_resume(RUN)?;
    check_condition!(runtime.shards[0].tick()?);
    usage(&runtime, cost * 2)?;
    Ok(())
}

#[test]
fn terminal_then_stale_recovery_preserves_peer() -> Check {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let cost = suspended(&db)?;
    let mut runtime = server(&db)?;
    runtime.recover_and_resume(RUN)?;
    check_condition!(runtime.shards[0].tick()?);
    runtime.cancel_run(RUN)?;
    runtime.recover_and_resume(RUN)?;
    runtime.recover_and_resume(PEER)?;
    usage(&runtime, cost * 2)?;
    check_condition!(runtime.shards[0].tick()?);
    usage(&runtime, cost)?;
    let terminal = db.events_for_run_full(RUN)?;
    check_condition!(matches!(
        terminal.last(),
        Some(vb_storage::JournalEvent::RunCancelled { .. })
    ));
    let result = runtime.shards[0].tick();
    usage(&runtime, cost)?;
    check_assert_eq!(result, Err(RuntimeError::RunAlreadyExists));
    check_assert_eq!(runtime.shards[0].command_queue_pending_for(PEER), 1);
    check_condition!(runtime.shards[0].aggregate_reservation(RUN).is_none());
    check_condition!(!runtime.shards[0].run_state_contains(RUN));
    check_condition!(runtime.shards[0].terminal_runs_contains(RUN));
    check_condition!(runtime.shards[0].tick()?);
    check_condition!(runtime.shards[0].pending_action_get(PEER).is_some());
    check_assert_eq!(db.events_for_run_full(RUN)?, terminal);
    runtime.kill_run(PEER)?;
    check_condition!(runtime.shards[0].tick()?);
    usage(&runtime, 0)
}

#[test]
fn duplicate_recovery_preserves_live_owner_and_queued_peer() -> Check {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let cost = suspended(&db)?;
    let mut runtime = server(&db)?;
    for run in [RUN, RUN, PEER] {
        runtime.recover_and_resume(run)?;
    }
    // pending_quota charges once per distinct submission, not once per command.
    check_assert_eq!(runtime.shards[0].command_queue_pending_for(RUN), 2);
    usage(&runtime, cost * 2)?;
    check_condition!(runtime.shards[0].tick()?);
    let ticket = runtime.shards[0]
        .pending_action_get(RUN)
        .ok_or("missing restored action")?;
    check_assert_eq!(
        runtime.shards[0].tick(),
        Err(RuntimeError::RunAlreadyExists)
    );
    usage(&runtime, cost * 2)?;
    check_assert_eq!(runtime.shards[0].pending_action_get(RUN), Some(ticket));
    check_assert_eq!(runtime.shards[0].command_queue_pending_for(PEER), 1);
    check_condition!(runtime.shards[0].tick()?);
    check_condition!(runtime.shards[0].pending_action_get(PEER).is_some());
    for run in [RUN, PEER] {
        runtime.cancel_run(run)?;
        check_condition!(runtime.shards[0].tick()?);
    }
    usage(&runtime, 0)
}
