//! Reopen a pending action. Refuse recovery twice, admit at the exact limit,
//! then cancel. The same runtime must remain usable after both refusals.
use super::{
    AggregateResourceBudget, AggregateResourceCapacity, CapabilitySet, CompiledWorkflow, RunId,
    RuntimeError, RuntimePolicy, ShardConfig, SlotIdx, SlotValue, TestResult, WorkflowDigest,
    capacity, charges, compare, pending_contract, workflow,
};
use std::num::NonZeroUsize;
use std::sync::Arc;
use vb_core::action::ActionTicket;
use vb_core::ids::TenantId;
use vb_runtime::journal::StorageRuntimeJournal;
use vb_runtime::runtime::Runtime;
use vb_storage::{FjallJournal, JournalEvent};

const RUN: RunId = RunId::new(71_011);
const TENANT: TenantId = TenantId::new(71_011);
const OWNER: u32 = 1;

fn canonical_workflow() -> TestResult<CompiledWorkflow> {
    let mut parts = workflow()?.to_parts();
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    let encoded = postcard::to_allocvec(&parts)?;
    parts.digest = WorkflowDigest::from_bytes(*blake3::hash(&encoded).as_bytes());
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

fn open_runtime(journal: &Arc<FjallJournal>, cost: u64) -> TestResult<Runtime> {
    let mut runtime = Runtime::new(
        NonZeroUsize::new(2).ok_or("zero shard count")?,
        ShardConfig::default(),
        StorageRuntimeJournal::shared_strict(Arc::clone(journal)),
    )?;
    runtime.set_resource_quotas(cost, cost)?;
    Ok(runtime)
}

fn check_cost(runtime: &Runtime, cost: u64) -> TestResult {
    compare(runtime.global_cost_usage(), cost)?;
    compare(
        runtime
            .usage_snapshot()
            .tenants()
            .tenant_cost_usage(TENANT)?,
        cost,
    )
}

fn check_owner(
    runtime: &Runtime,
    budget: AggregateResourceBudget,
    limit: AggregateResourceCapacity,
    ticket: Option<ActionTicket>,
) -> TestResult {
    let count = usize::from(ticket.is_some());
    let usage = charges(budget, count)?;
    let status = runtime.shard_status(OWNER)?;
    compare(status.aggregate_capacity, Some(limit))?;
    compare(status.command_queue_depth, 0)?;
    compare(status.active_runs, count)?;
    compare(status.active_usage, usage)?;
    compare(runtime.lookup_pending_action_ticket(RUN, 0), ticket)?;
    compare(
        runtime.pending_boundary_snapshot(2).pending_action_count(),
        count,
    )?;
    check_cost(runtime, usage.max_cost_units)
}

fn persist_action(
    directory: &std::path::Path,
    compiled: CompiledWorkflow,
    budget: AggregateResourceBudget,
    limit: AggregateResourceCapacity,
) -> TestResult<(ActionTicket, Vec<JournalEvent>)> {
    let journal = Arc::new(FjallJournal::open(directory, None)?);
    let contracts: Box<[vb_core::action::ActionContract]> = Box::from([pending_contract()?]);
    vb_storage::submit_artifact_with_contracts(
        &journal,
        &compiled,
        RuntimePolicy::Strict,
        &contracts,
    )?;
    let mut runtime = open_runtime(&journal, budget.max_cost_units)?;
    runtime.set_shard_aggregate_capacity(OWNER, limit)?;
    runtime.submit_direct_with_tenant_inputs_grants_and_contracts(
        RUN,
        compiled,
        Box::from([(SlotIdx::ZERO, SlotValue::Bool(false))]),
        CapabilitySet::empty(),
        contracts,
        TENANT,
    )?;
    compare(runtime.tick_all(), Ok(true))?;
    let ticket = runtime
        .lookup_pending_action_ticket(RUN, 0)
        .ok_or("missing pending ticket")?;
    check_owner(&runtime, budget, limit, Some(ticket))?;
    Ok((ticket, journal.events_for_run_full(RUN)?))
}

fn check_terminal(
    events: &[JournalEvent],
    before: &[JournalEvent],
    ticket: ActionTicket,
) -> TestResult {
    let suffix = events
        .strip_prefix(before)
        .ok_or("recovery changed the admitted prefix")?;
    let [
        JournalEvent::ActionAbandoned {
            ticket: abandoned, ..
        },
        JournalEvent::RunCancelled { run, .. },
    ] = suffix
    else {
        return Err(format!("unexpected cancellation suffix {suffix:?}").into());
    };
    compare(*abandoned, ticket)?;
    compare(*run, RUN)
}

#[test]
fn cold_recovery_refusals_preserve_ticket_and_release_budget() -> TestResult {
    let dir = tempfile::tempdir()?;
    let compiled = canonical_workflow()?;
    let budget = AggregateResourceBudget::from_workflow(&compiled)?;
    let cost = budget.max_cost_units;
    let steps = u64::from(budget.max_steps_executable);
    let exact = AggregateResourceCapacity {
        max_cost_units: cost,
        ..capacity(steps)
    };
    let short_cost = cost.checked_sub(1).ok_or("zero action cost")?;
    let short_steps = steps.checked_sub(1).ok_or("zero step bound")?;
    let (ticket, before) = persist_action(dir.path(), compiled, budget, exact)?;

    let journal = Arc::new(FjallJournal::open(dir.path(), None)?);
    let mut runtime = open_runtime(&journal, cost)?;
    compare(
        journal.events_for_run_full(RUN)?.as_slice(),
        before.as_slice(),
    )?;
    let other = runtime.shard_status(0)?;
    let empty = runtime.shard_status(OWNER)?;
    compare(empty.aggregate_capacity, None)?;
    compare(
        runtime.shard_status(2),
        Err(RuntimeError::ShardNotFound { shard: 2 }),
    )?;
    compare(
        runtime.set_shard_aggregate_capacity(2, exact),
        Err(RuntimeError::ShardNotFound { shard: 2 }),
    )?;
    compare(runtime.shard_status(0)?, other)?;
    compare(runtime.shard_status(OWNER)?, empty)?;
    for (resource, requested, available, limit) in [
        (
            "max_cost_units",
            cost,
            short_cost,
            AggregateResourceCapacity {
                max_cost_units: short_cost,
                ..exact
            },
        ),
        (
            "max_steps_executable",
            steps,
            short_steps,
            AggregateResourceCapacity {
                max_steps_executable: short_steps,
                ..exact
            },
        ),
    ] {
        runtime.set_shard_aggregate_capacity(OWNER, limit)?;
        runtime.recover_and_resume(RUN)?;
        // The shared ledger owns the queued charge before local admission.
        check_cost(&runtime, cost)?;
        let pending = runtime.shard_status(OWNER)?;
        compare(pending.command_queue_depth, 1)?;
        compare(pending.active_usage, charges(budget, 0)?)?;
        compare(pending.active_runs, 0)?;
        compare(runtime.lookup_pending_action_ticket(RUN, 0), None)?;
        compare(
            runtime.tick_all(),
            Err(RuntimeError::ResourceQuotaExceeded {
                resource,
                requested,
                available,
            }),
        )?;
        check_owner(&runtime, budget, limit, None)?;
        compare(
            journal.events_for_run_full(RUN)?.as_slice(),
            before.as_slice(),
        )?;
    }

    runtime.set_shard_aggregate_capacity(OWNER, exact)?;
    runtime.recover_and_resume(RUN)?;
    compare(runtime.tick_all(), Ok(true))?;
    check_owner(&runtime, budget, exact, Some(ticket))?;
    compare(
        journal.events_for_run_full(RUN)?.as_slice(),
        before.as_slice(),
    )?;
    compare(
        runtime.set_shard_aggregate_capacity(OWNER, capacity(0)),
        Err(RuntimeError::ResourceQuotaExceeded {
            resource: "max_steps_executable",
            requested: steps,
            available: 0,
        }),
    )?;
    check_owner(&runtime, budget, exact, Some(ticket))?;
    runtime.cancel_run(RUN)?;
    compare(runtime.tick_all(), Ok(true))?;
    check_owner(&runtime, budget, exact, None)?;
    runtime.set_shard_aggregate_capacity(OWNER, capacity(0))?;
    check_owner(&runtime, budget, capacity(0), None)?;
    compare(runtime.shard_status(0)?, other)?;
    check_terminal(&journal.events_for_run_full(RUN)?, &before, ticket)
}
