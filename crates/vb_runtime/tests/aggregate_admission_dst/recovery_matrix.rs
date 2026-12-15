//! Check every nonempty durable subset against TLC's direct Recover edges.
//! Each probe starts a new runtime. Replaying a pending action must never write.
use super::{Actor, Projection, TestResult, actors, compare, steps, visit_rows};
use crate::{
    CapabilitySet, CompiledWorkflow, RuntimePolicy, ShardConfig, SlotIdx, SlotValue,
    WorkflowDigest, pending_contract,
};
use std::num::NonZeroUsize;
use std::sync::Arc;
use vb_core::action::ActionTicket;
use vb_core::ids::TenantId;
use vb_runtime::journal::StorageRuntimeJournal;
use vb_runtime::runtime::Runtime;
use vb_storage::{FjallJournal, JournalEvent};

const TENANT: TenantId = TenantId::new(12);

struct Admission {
    run: vb_core::RunId,
    ticket: ActionTicket,
    prefix: Vec<JournalEvent>,
    inputs: vb_storage::RunInputsRecord,
}

fn open(journal: &Arc<FjallJournal>) -> TestResult<Runtime> {
    let mut runtime = Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig::default(),
        StorageRuntimeJournal::shared_strict(Arc::clone(journal)),
    )?;
    runtime.set_resource_quotas(6, 6)?;
    Ok(runtime)
}

fn persist(runtime: &mut Runtime, journal: &FjallJournal, actor: &Actor) -> TestResult<Admission> {
    let mut parts = actor.workflow.to_parts();
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest =
        WorkflowDigest::from_bytes(*blake3::hash(&postcard::to_allocvec(&parts)?).as_bytes());
    let workflow = CompiledWorkflow::try_from_parts(parts)?;
    let contracts = Box::from([pending_contract()?]);
    vb_storage::submit_artifact_with_contracts(
        journal,
        &workflow,
        RuntimePolicy::Strict,
        &contracts,
    )?;
    let run = actor.reservation.run;
    runtime.submit_direct_with_tenant_inputs_grants_and_contracts(
        run,
        workflow,
        Box::from([(SlotIdx::ZERO, SlotValue::Bool(false))]),
        CapabilitySet::empty(),
        contracts,
        TENANT,
    )?;
    compare(runtime.tick_all(), Ok(true))?;
    Ok(Admission {
        run,
        ticket: runtime
            .lookup_pending_action_ticket(run, 0)
            .ok_or("missing admitted ticket")?,
        prefix: journal.events_for_run_full(run)?,
        inputs: journal.run_inputs(run)?.ok_or("missing retained input")?,
    })
}

struct Fixture {
    durable: u8,
    directory: tempfile::TempDir,
    admissions: Vec<Admission>,
}

impl Fixture {
    fn new(durable: u8, actors: &[Actor; 3]) -> TestResult<Self> {
        let directory = tempfile::tempdir()?;
        let path = directory.path();
        let journal = Arc::new(FjallJournal::open(path, None)?);
        let mut runtime = open(&journal)?;
        let mut admissions = Vec::new();
        for actor in actors {
            if durable & actor.bit != 0 {
                admissions.push(persist(&mut runtime, &journal, actor)?);
            }
        }
        drop(runtime);
        drop(journal);
        Ok(Self {
            durable,
            directory,
            admissions,
        })
    }

    fn check(
        &self,
        journal: &FjallJournal,
        runtime: &Runtime,
        row: &Projection,
        owners: u8,
    ) -> TestResult {
        let status = runtime.shard_status(0)?;
        compare(status.command_queue_depth, 0)?;
        compare(status.aggregate_capacity, Some(row.cap))?;
        compare(status.active_runs, usize::try_from(owners.count_ones())?)?;
        compare(
            status.active_usage.max_active_runs,
            u64::from(owners.count_ones()),
        )?;
        compare(
            status.active_usage.max_steps_executable,
            steps(u8::try_from(owners.count_ones())?)?,
        )?;
        let cost = row.cost(owners)?;
        compare(status.active_usage.max_cost_units, cost)?;
        compare(runtime.global_cost_usage(), cost)?;
        compare(
            runtime
                .usage_snapshot()
                .tenants()
                .tenant_cost_usage(TENANT)?,
            cost,
        )?;
        for actor in &row.actors {
            let run = actor.reservation.run;
            let saved = self.admissions.iter().find(|entry| entry.run == run);
            compare(saved.is_some(), self.durable & actor.bit != 0)?;
            let expected = saved
                .filter(|_| owners & actor.bit != 0)
                .map(|entry| entry.ticket);
            compare(runtime.lookup_pending_action_ticket(run, 0), expected)?;
            compare(
                journal.run_inputs(run)?.as_ref(),
                saved.map(|entry| &entry.inputs),
            )?;
            let prefix = saved.map_or(&[][..], |entry| entry.prefix.as_slice());
            compare(journal.events_for_run_full(run)?.as_slice(), prefix)?;
        }
        Ok(())
    }

    fn recover(&self, row: &Projection, owners: u8) -> TestResult<(Arc<FjallJournal>, Runtime)> {
        let journal = Arc::new(FjallJournal::open(self.directory.path(), None)?);
        let mut runtime = open(&journal)?;
        runtime.set_shard_aggregate_capacity(0, row.cap)?;
        let mut live = 0;
        self.check(&journal, &runtime, row, live)?;
        for actor in &row.actors {
            if actor.bit & owners != 0 {
                runtime.recover_and_resume(actor.reservation.run)?;
                compare(runtime.tick_all(), Ok(true))?;
                live |= actor.bit;
                self.check(&journal, &runtime, row, live)?;
            }
        }
        compare(live, owners)?;
        Ok((journal, runtime))
    }

    fn probe(&self, row: &Projection, candidate: &Actor, accepted: bool) -> TestResult {
        let (journal, mut runtime) = self.recover(row, row.owners)?;
        let mut owners = row.owners;
        runtime.recover_and_resume(candidate.reservation.run)?;
        let result = runtime.tick_all();
        if accepted {
            compare(result, Ok(true))?;
            owners |= candidate.bit;
        } else {
            row.check_refusal(result, owners | candidate.bit, row.cap)?;
        }
        self.check(&journal, &runtime, row, owners)
    }

    fn replay(&self, row: &Projection, mask: u8, counts: &mut Counts) -> TestResult {
        if row.owners & !self.durable != 0 || row.owners == self.durable {
            return Ok(());
        }
        if row.owners != 0 {
            // Restart while some admissions are still recoverable. A new runtime
            // must begin empty and retain all durable tickets and prefixes.
            drop(self.recover(row, row.owners)?);
            drop(self.recover(row, 0)?);
            counts.restarts = counts
                .restarts
                .checked_add(1)
                .ok_or("restart count overflow")?;
        }
        for actor in &row.actors {
            if self.durable & !row.owners & actor.bit != 0 {
                let accepted = mask & actor.bit != 0;
                self.probe(row, actor, accepted).map_err(|err| {
                    format!(
                        "durable {}, owners {}, capacity {:?}, run {:?}: {err}",
                        self.durable, row.owners, row.cap, actor.reservation.run
                    )
                })?;
                counts.outcomes.push(accepted);
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Counts {
    outcomes: Vec<bool>,
    restarts: usize,
}

#[test]
fn recover_every_projected_pending_action() -> TestResult {
    let actors = actors()?;
    let mut counts = Counts::default();
    for durable in 1..=7 {
        let fixture = Fixture::new(durable, &actors)?;
        visit_rows(|row, mask, _, _| fixture.replay(row, mask, &mut counts))?;
    }
    compare(counts.restarts, 66)?;
    compare(counts.outcomes.len(), 182)?;
    compare(
        counts
            .outcomes
            .into_iter()
            .filter(|outcome| *outcome)
            .count(),
        107,
    )
}
