#![forbid(unsafe_code)]

//! Keep one action pending while other submissions contend for the same shard.
#[path = "aggregate_admission_dst/cold_recovery.rs"]
mod cold_recovery;
#[path = "support/dst.rs"]
mod dst;
#[path = "aggregate_admission_dst/shard_reservations.rs"]
mod shard_reservations;

use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
use vb_core::capability::CapabilitySet;
use vb_core::workflow::{CompiledNodeKind, ResourceContract, WorkflowParts, node};
use vb_core::{
    ActionId, AggregateReservation, AggregateResourceBudget, AggregateResourceCapacity,
    AggregateResourceUsage, CompiledInputConstraint, CompiledInputSlot, CompiledWorkflow,
    InputSlotKind, RunId, RuntimePolicy, SlotIdx, SlotValue, StepIdx, WorkflowDigest,
};
use vb_runtime::RuntimeError;
use vb_runtime::shard::{Shard, ShardCommand, ShardConfig};
use vb_runtime::trace::TraceEvent;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[track_caller]
fn compare<T: PartialEq + std::fmt::Debug>(actual: T, expected: T) -> TestResult {
    if actual != expected {
        return Err(format!(
            "{}: expected {expected:?}, got {actual:?}",
            std::panic::Location::caller()
        )
        .into());
    }
    Ok(())
}

fn workflow() -> TestResult<CompiledWorkflow> {
    workflow_with_retries(ResourceContract::DEFAULT.max_retry_attempts, 1)
}

fn workflow_with_retries(max_retry_attempts: u16, digest_byte: u8) -> TestResult<CompiledWorkflow> {
    let action = node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
        name: Box::from("aggregate-admission"),
        digest: WorkflowDigest::from_bytes([digest_byte; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        entry: StepIdx::ZERO,
        nodes: Box::from([
            action,
            vb_core::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            ),
        ]),
        slot_count: 1,
        symbols_count: 0,
        constants: Box::new([]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        step_names: Box::new([]),
        resource_contract: ResourceContract {
            max_retry_attempts,
            ..ResourceContract::DEFAULT
        },
        input_slots: Box::from([CompiledInputSlot {
            slot: SlotIdx::ZERO,
            kind: InputSlotKind::Any,
            constraint: CompiledInputConstraint::required(),
        }]),
    })?)
}

fn pending_contract() -> TestResult<ActionContract> {
    Ok(ActionContract {
        id: ActionId::new(0),
        name: ActionName::new("pending")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    })
}

fn submit(shard: &Shard, run: RunId, workflow: &CompiledWorkflow) -> TestResult {
    let contract = pending_contract()?;
    shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
        run,
        workflow: workflow.clone(),
        inputs: Box::from([(SlotIdx::ZERO, SlotValue::Bool(false))]),
        caps: CapabilitySet::empty(),
        action_contracts: Box::from([contract]),
    })?;
    Ok(())
}

fn capacity(max_steps_executable: u64) -> AggregateResourceCapacity {
    AggregateResourceCapacity {
        max_steps_executable,
        max_action_tickets: u64::MAX,
        max_parallel_in_flight: u32::MAX,
        max_gather_pages: u64::MAX,
        max_gather_items: u64::MAX,
        max_result_bytes: u64::MAX,
        max_total_slots_written: u64::MAX,
        max_timer_entries: u64::MAX,
        max_trace_events: u64::MAX,
        max_active_runs: u64::MAX,
        max_queue_depth: u64::MAX,
        max_journal_batch_bytes: u64::MAX,
        max_ipc_payload_bytes: u64::MAX,
        max_blob_bytes: u64::MAX,
        max_input_bytes: u64::MAX,
        max_step_budget_per_tick: u64::MAX,
        max_transitions_per_tick: u64::MAX,
        max_open_gates: u64::MAX,
        max_signal_subscriptions: u64::MAX,
        max_incident_emissions: u64::MAX,
        max_transitions: u64::MAX,
        max_journal_bytes_total: u64::MAX,
        max_value_store_entries: u64::MAX,
        max_cost_units: u64::MAX,
        tenant_quota_cost_units: u64::MAX,
        global_quota_cost_units: u64::MAX,
    }
}

// All submissions have the same fixed budget. Recompute each dimension
// from the number of live IDs, independently of the runtime's add/subtract paths.
fn charges(budget: AggregateResourceBudget, count: usize) -> TestResult<AggregateResourceUsage> {
    let n = u64::try_from(count)?;
    let scale = |value: u64| value.checked_mul(n).ok_or("aggregate oracle overflow");
    Ok(AggregateResourceUsage {
        max_steps_executable: scale(u64::from(budget.max_steps_executable))?,
        max_action_tickets: scale(u64::from(budget.max_action_tickets))?,
        max_parallel_in_flight: scale(u64::from(budget.max_parallel_in_flight))?,
        max_gather_pages: scale(u64::from(budget.max_gather_pages))?,
        max_gather_items: scale(u64::from(budget.max_gather_items))?,
        max_result_bytes: scale(u64::from(budget.max_result_bytes))?,
        max_total_slots_written: scale(u64::from(budget.max_total_slots_written))?,
        max_timer_entries: scale(u64::from(budget.max_timer_entries))?,
        max_trace_events: scale(budget.max_trace_events)?,
        max_active_runs: n,
        max_queue_depth: scale(u64::from(budget.max_queue_depth))?,
        max_journal_batch_bytes: scale(u64::from(budget.max_journal_batch_bytes))?,
        max_ipc_payload_bytes: scale(u64::from(budget.max_ipc_payload_bytes))?,
        max_blob_bytes: scale(budget.max_blob_bytes)?,
        max_input_bytes: scale(u64::from(budget.max_input_bytes))?,
        max_step_budget_per_tick: scale(budget.max_step_budget_per_tick)?,
        max_transitions_per_tick: scale(budget.max_transitions_per_tick)?,
        max_open_gates: scale(u64::from(budget.max_open_gates))?,
        max_signal_subscriptions: scale(u64::from(budget.max_signal_subscriptions))?,
        max_incident_emissions: scale(budget.max_incident_emissions)?,
        max_transitions: scale(budget.max_transitions)?,
        max_journal_bytes_total: scale(budget.max_journal_bytes_total)?,
        max_value_store_entries: scale(budget.max_value_store_entries)?,
        max_cost_units: scale(budget.max_cost_units)?,
    })
}

const RUNS: u32 = 4;

fn check_ledger(shard: &Shard, budget: AggregateResourceBudget, active: &[RunId]) -> TestResult {
    let expected = charges(budget, active.len())?;
    let status = shard.status();
    compare(status.active_runs, active.len())?;
    compare(status.command_queue_depth, 0)?;
    compare(status.active_usage, expected)?;
    compare(shard.usage_snapshot().aggregate, expected)?;
    compare(shard.global_cost_usage(), expected.max_cost_units)?;
    for id in 1..=RUNS {
        let run = RunId::new(u64::from(id));
        let reservation = active.contains(&run).then_some(AggregateReservation {
            run,
            requested: budget,
        });
        compare(shard.aggregate_reservation(run), reservation)?;
    }
    Ok(())
}

// Drain between ticks so a previous successful submission for this ID
// cannot mask a missing trace or make a refused retry look accepted.
fn check_submission_trace(shard: &mut Shard, expected: Option<RunId>) -> TestResult {
    let events = shard.trace_ring_mut().drain();
    compare(shard.trace_ring().dropped(), 0)?;
    let mut submitted = events.iter().filter_map(|event| match event {
        TraceEvent::RunSubmitted { run } => Some(*run),
        _ => None,
    });
    compare(submitted.next(), expected)?;
    compare(submitted.next(), None)?;
    if let Some(run) = expected {
        compare(events.first(), Some(&TraceEvent::RunSubmitted { run }))?;
    }
    Ok(())
}

fn cancel(shard: &mut Shard, run: RunId) -> TestResult {
    shard.enqueue(ShardCommand::Cancel { run, reason: None })?;
    compare(shard.tick(), Ok(true))?;
    check_submission_trace(shard, None)
}

#[test]
fn rejected_submission_releases_only_its_own_charge() -> TestResult {
    let workflow = workflow()?;
    let budget = AggregateResourceBudget::from_workflow(&workflow)?;
    let steps = u64::from(budget.max_steps_executable);
    let smaller = steps.checked_sub(1).ok_or("expected nonzero step charge")?;
    let both = steps.checked_mul(2).ok_or("step charge overflow")?;
    // Check both aggregate refusal and a separate submit failure before admission.
    for (max_active_runs, cap, expected) in [
        (
            2,
            capacity(steps),
            RuntimeError::ResourceQuotaExceeded {
                resource: "max_steps_executable",
                requested: both,
                available: steps,
            },
        ),
        (
            1,
            capacity(both),
            RuntimeError::ActiveRunCapacityExceeded { capacity: 1 },
        ),
    ] {
        let mut shard = Shard::new(ShardConfig {
            max_active_runs,
            command_queue_capacity: 16,
            trace_capacity: 16,
            policy: RuntimePolicy::Relaxed,
            ..ShardConfig::default()
        })?;
        shard.set_aggregate_capacity(cap)?;
        let first = RunId::new(1);
        let second = RunId::new(2);
        submit(&shard, first, &workflow)?;
        compare(shard.tick(), Ok(true))?;
        check_submission_trace(&mut shard, Some(first))?;
        check_ledger(&shard, budget, &[first])?;
        compare(
            shard.set_aggregate_capacity(capacity(smaller)),
            Err(RuntimeError::ResourceQuotaExceeded {
                resource: "max_steps_executable",
                requested: steps,
                available: smaller,
            }),
        )?;
        compare(shard.status().aggregate_capacity, Some(cap))?;
        submit(&shard, second, &workflow)?;
        compare(shard.tick(), Err(expected))?;
        check_submission_trace(&mut shard, None)?;
        check_ledger(&shard, budget, &[first])?;
        cancel(&mut shard, first)?;
        check_ledger(&shard, budget, &[])?;
        submit(&shard, second, &workflow)?;
        compare(shard.tick(), Ok(true))?;
        check_submission_trace(&mut shard, Some(second))?;
        check_ledger(&shard, budget, &[second])?;
        cancel(&mut shard, second)?;
        check_ledger(&shard, budget, &[])?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug)]
enum Command {
    Limit(u32),
    Toggle(RunId),
}

struct History {
    workflow: CompiledWorkflow,
    budget: AggregateResourceBudget,
    shard: Shard,
    live: Vec<RunId>,
    limit: u64,
}

fn excess(requested: u64, available: u64) -> RuntimeError {
    RuntimeError::ResourceQuotaExceeded {
        resource: "max_steps_executable",
        requested,
        available,
    }
}

impl History {
    fn apply(&mut self, command: Command) -> TestResult {
        let current = charges(self.budget, self.live.len())?;
        match command {
            Command::Limit(count) => {
                let requested = charges(self.budget, usize::try_from(count)?)?.max_steps_executable;
                let result = self.shard.set_aggregate_capacity(capacity(requested));
                if current.max_steps_executable > requested {
                    compare(result, Err(excess(current.max_steps_executable, requested)))?;
                } else {
                    result?;
                    self.limit = requested;
                }
            }
            Command::Toggle(run) if self.live.contains(&run) => {
                cancel(&mut self.shard, run)?;
                self.live.retain(|id| *id != run);
            }
            Command::Toggle(run) => {
                let next = charges(
                    self.budget,
                    self.live.len().checked_add(1).ok_or("run count overflow")?,
                )?;
                submit(&self.shard, run, &self.workflow)?;
                // Enqueue reserves only cost. Active usage changes at dispatch.
                compare(self.shard.global_cost_usage(), next.max_cost_units)?;
                compare(self.shard.status().active_usage, current)?;
                compare(self.shard.aggregate_reservation(run), None)?;
                if next.max_steps_executable > self.limit {
                    compare(
                        self.shard.tick(),
                        Err(excess(next.max_steps_executable, self.limit)),
                    )?;
                    check_submission_trace(&mut self.shard, None)?;
                } else {
                    compare(self.shard.tick(), Ok(true))?;
                    check_submission_trace(&mut self.shard, Some(run))?;
                    self.live.push(run);
                }
            }
        }
        compare(
            self.shard.status().aggregate_capacity,
            Some(capacity(self.limit)),
        )?;
        check_ledger(&self.shard, self.budget, &self.live)
    }
}

fn history(sim: &mut dst::Simulation) -> TestResult {
    let workflow = workflow()?;
    let mut history = History {
        budget: AggregateResourceBudget::from_workflow(&workflow)?,
        workflow,
        shard: Shard::new(ShardConfig {
            max_active_runs: usize::try_from(RUNS)?,
            command_queue_capacity: 16,
            trace_capacity: 16,
            policy: RuntimePolicy::Relaxed,
            ..ShardConfig::default()
        })?,
        live: Vec::with_capacity(usize::try_from(RUNS)?),
        limit: 0,
    };
    use Command::{Limit, Toggle};
    let first = RunId::new(1);
    let second = RunId::new(2);
    let third = RunId::new(3);
    // Force saturation, a refused shrink, a failed submit and a successful retry.
    let prefix = [
        Limit(2),
        Toggle(first),
        Toggle(second),
        Limit(1),
        Toggle(third),
        Toggle(first),
        Toggle(third),
    ];
    let generated = (0..64).map(|_| {
        if sim.choose(3) == 0 {
            Limit(sim.choose(RUNS.saturating_add(1)))
        } else {
            Toggle(RunId::new(u64::from(sim.choose(RUNS).saturating_add(1))))
        }
    });
    for (step, command) in prefix.into_iter().chain(generated).enumerate() {
        history
            .apply(command)
            .map_err(|err| format!("step={step} {command:?}: {err}"))?;
    }
    for id in 1..=RUNS {
        let run = RunId::new(u64::from(id));
        if history.live.contains(&run) {
            history
                .apply(Toggle(run))
                .map_err(|err| format!("drain run={id}: {err}"))?;
        }
    }
    check_ledger(&history.shard, history.budget, &[])
}

#[test]
fn seeded_aggregate_admission_history() {
    dst::campaign(|sim| {
        let result = history(sim);
        assert!(result.is_ok(), "seed={} {result:?}", sim.seed());
    });
}

struct RefuseHeader;

impl vb_runtime::journal::RuntimeJournal for RefuseHeader {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        Some(vb_storage::DurabilityProfile::Volatile)
    }

    fn probe(&self) -> vb_runtime::RuntimeResult<()> {
        Ok(())
    }

    fn append(&self, _: vb_runtime::journal::RuntimeJournalEvent) -> vb_runtime::RuntimeResult<()> {
        Err(RuntimeError::JournalPoisoned)
    }

    fn append_sequenced_batch(
        &self,
        events: &[vb_runtime::journal::RuntimeJournalEvent],
        _: vb_storage::EventSeq,
    ) -> vb_runtime::RuntimeResult<()> {
        if matches!(
            events.first(),
            Some(vb_runtime::journal::RuntimeJournalEvent::RunSubmitted { .. })
        ) {
            return Err(RuntimeError::from(vb_storage::JournalError::QueueFull));
        }
        Err(RuntimeError::JournalPoisoned)
    }
}

#[test]
fn refused_admission_header_never_publishes_submission() -> TestResult {
    let workflow = workflow()?;
    let budget = AggregateResourceBudget::from_workflow(&workflow)?;
    let mut shard = Shard::new_with_journal(
        ShardConfig {
            policy: RuntimePolicy::Relaxed,
            max_active_runs: 2,
            trace_capacity: 16,
            ..ShardConfig::default()
        },
        std::sync::Arc::new(RefuseHeader),
    )?;
    shard.set_aggregate_capacity(capacity(u64::from(budget.max_steps_executable)))?;
    submit(&shard, RunId::new(1), &workflow)?;
    let result = shard.tick();
    if !matches!(&result, Err(RuntimeError::AdmissionHeaderPersistenceFailed {source})
            if matches!(source.as_ref(), vb_storage::JournalError::QueueFull))
    {
        return Err(format!("expected refused admission header, got {result:?}").into());
    }
    check_submission_trace(&mut shard, None)?;
    compare(shard.counters().snapshot().runs_submitted, 0)?;
    check_ledger(&shard, budget, &[])
}

#[test]
fn incident_limit_refuses_overcommit_and_shrink_until_release() -> TestResult {
    let workflow = workflow()?;
    let budget = AggregateResourceBudget::from_workflow(&workflow)?;
    // Reserve for the action and its finish node.
    compare(budget.max_incident_emissions, 2)?;
    compare(budget.max_transitions, 8)?;
    let cap = AggregateResourceCapacity {
        max_incident_emissions: 2,
        ..capacity(u64::MAX)
    };
    let mut shard = Shard::new(ShardConfig {
        max_active_runs: 2,
        trace_capacity: 16,
        policy: RuntimePolicy::Relaxed,
        ..ShardConfig::default()
    })?;
    shard.set_aggregate_capacity(cap)?;
    let first = RunId::new(1);
    let second = RunId::new(2);
    submit(&shard, first, &workflow)?;
    compare(shard.tick(), Ok(true))?;
    check_submission_trace(&mut shard, Some(first))?;
    check_ledger(&shard, budget, &[first])?;

    submit(&shard, second, &workflow)?;
    compare(
        shard.tick(),
        Err(RuntimeError::ResourceQuotaExceeded {
            resource: "max_incident_emissions",
            requested: 4,
            available: 2,
        }),
    )?;
    check_submission_trace(&mut shard, None)?;
    check_ledger(&shard, budget, &[first])?;
    compare(
        shard.set_aggregate_capacity(AggregateResourceCapacity {
            max_incident_emissions: 0,
            ..cap
        }),
        Err(RuntimeError::ResourceQuotaExceeded {
            resource: "max_incident_emissions",
            requested: 2,
            available: 0,
        }),
    )?;
    compare(shard.status().aggregate_capacity, Some(cap))?;
    check_ledger(&shard, budget, &[first])?;

    cancel(&mut shard, first)?;
    check_ledger(&shard, budget, &[])?;
    submit(&shard, second, &workflow)?;
    compare(shard.tick(), Ok(true))?;
    check_submission_trace(&mut shard, Some(second))?;
    check_ledger(&shard, budget, &[second])?;
    cancel(&mut shard, second)?;
    let closed = AggregateResourceCapacity {
        max_incident_emissions: 0,
        ..cap
    };
    shard.set_aggregate_capacity(closed)?;
    compare(shard.status().aggregate_capacity, Some(closed))?;
    check_ledger(&shard, budget, &[])
}
