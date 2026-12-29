use crate::shard::{Shard, ShardCommand};
use vb_core::ids::TenantId;
use vb_core::workflow::node;

const RUN: RunId = RunId::new(951);
const OTHER: RunId = RunId::new(952);
const TENANT: TenantId = TenantId::new(77);
const CLOCK: u64 = 42_000;
const ACTION: ActionId = ActionId::new(0);
const INPUT: SlotIdx = SlotIdx::new(2);
const ROUTES: [&str; 8] = [
    "Contracts",
    "InputsContracts",
    "Inputs",
    "Lifetime",
    "PrePersisted",
    "Submit",
    "TenantInputsContracts",
    "Tenant",
];
type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

struct Submission<'a> {
    route: &'a str,
    workflow: vb_core::CompiledWorkflow,
    inputs: Box<[(SlotIdx, SlotValue)]>,
    caps: CapabilitySet,
    contracts: Box<[ActionContract]>,
    budget: vb_core::budget::AggregateResourceBudget,
}

impl<'a> Submission<'a> {
    fn new(route: &'a str) -> Check<Self> {
        let mut parts = suspended_workflow().ok_or("missing action")?.to_parts();
        parts.nodes = Box::new([
            node(
                StepIdx::ZERO,
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(SlotIdx::ZERO),
                Some(StepIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Do {
                    action: ACTION,
                    input: SlotIdx::ZERO,
                },
                Some(SlotIdx::new(1)),
                Some(StepIdx::new(2)),
            ),
            node(
                StepIdx::new(2),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(1),
                },
                None,
                None,
            ),
        ]);
        parts.constants = Box::new([ConstValue::I64(17)]);
        parts.slot_count = 3;
        let inputs: Box<[(SlotIdx, SlotValue)]> = if matches!(
            route,
            "Inputs" | "InputsContracts" | "TenantInputsContracts"
        ) {
            parts.input_slots = Box::new([CompiledInputSlot {
                slot: INPUT,
                kind: InputSlotKind::Any,
                constraint: CompiledInputConstraint::required(),
            }]);
            Box::new([(INPUT, SlotValue::I64(303))])
        } else {
            parts.input_slots = Box::default();
            Box::default()
        };
        parts.digest = WorkflowDigest::from_bytes([0; 32]);
        parts.digest =
            WorkflowDigest::from_bytes(*blake3::hash(&postcard::to_allocvec(&parts)?).as_bytes());
        let workflow = vb_core::CompiledWorkflow::try_from_parts(parts)?;
        let mut budget = vb_core::budget::AggregateResourceBudget::from_workflow(&workflow)?;
        check_condition!(budget.max_cost_units > 0);
        if route == "Lifetime" {
            budget.max_run_time_seconds = 13;
        }
        let (caps, contracts) = if route.ends_with("Contracts") {
            (
                action_grants(ACTION),
                action_contracts_through(ACTION, 1, 1),
            )
        } else {
            (CapabilitySet::empty(), Box::default())
        };
        Ok(Self {
            route,
            workflow,
            inputs,
            caps,
            contracts,
            budget,
        })
    }

    fn command(&self, run: RunId) -> Check<ShardCommand> {
        let workflow = self.workflow.clone();
        let caps = self.caps.clone();
        let tenant = TENANT;
        Ok(match self.route {
            "Submit" => ShardCommand::Submit {
                run,
                workflow,
                caps,
            },
            "Lifetime" => ShardCommand::SubmitWithLifetimeCap {
                run,
                workflow,
                caps,
                max_run_time_seconds: std::num::NonZeroU64::new(13).ok_or("lifetime")?,
            },
            "PrePersisted" => ShardCommand::SubmitPrePersisted {
                run,
                workflow,
                caps,
            },
            "Tenant" => ShardCommand::SubmitTenantScoped {
                run,
                workflow,
                caps,
                tenant,
            },
            "Inputs" => ShardCommand::SubmitWithInputs {
                run,
                workflow,
                inputs: self.inputs.clone(),
                caps,
            },
            "Contracts" => ShardCommand::SubmitWithContracts {
                run,
                workflow,
                caps,
                action_contracts: self.contracts.clone(),
            },
            "InputsContracts" => ShardCommand::SubmitWithInputsAndContracts {
                run,
                workflow,
                inputs: self.inputs.clone(),
                caps,
                action_contracts: self.contracts.clone(),
            },
            "TenantInputsContracts" => ShardCommand::SubmitTenantWithInputsAndContracts {
                run,
                workflow,
                inputs: self.inputs.clone(),
                caps,
                action_contracts: self.contracts.clone(),
                tenant,
            },
            _ => return Err(self.route.to_owned().into()),
        })
    }

    fn check_live(&self, shard: &Shard, rows: &[RuntimeJournalEvent]) -> Check {
        use RuntimeJournalEvent as E;
        let state = shard.run_state_get(RUN).ok_or("missing run")?;
        check_assert_eq!(shard.runtime_state_get(RUN), Some(RuntimeState::Running));
        check_assert_eq!(state.workflow, self.workflow);
        check_assert_eq!(state.frame.pc(), StepIdx::new(1));
        check_assert_eq!(state.run_started_millis, Some(CLOCK));
        check_assert_eq!(state.action_contracts, self.contracts);
        for (slot, value) in &self.inputs {
            check_assert_eq!(state.frame.read_slot(*slot)?, value);
        }
        let digest = self.workflow.digest();
        let mut admission = crate::admission::RunAdmission::with_budget(
            digest,
            RUN,
            self.caps.clone(),
            RuntimePolicy::Relaxed,
            self.budget,
        )
        .with_input_digest(vb_storage::RunInputBinding::Digest(
            vb_storage::inputs::compute_input_digest(&self.inputs)?,
        ));
        if self.route.starts_with("Tenant") {
            admission = admission.with_tenant(TENANT);
        }
        check_assert_eq!(state.admission.as_ref(), Some(&admission));
        for event in rows {
            check_assert_eq!(event.run_id(), RUN);
            match event {
                E::RunSubmitted { workflow, .. } => check_assert_eq!(*workflow, digest),
                E::RunAdmission { admission: actual } => check_assert_eq!(actual, &admission),
                E::TenantAdmission {
                    tenant, cost_units, ..
                } => check_assert_eq!((*tenant, *cost_units), (TENANT, self.budget.max_cost_units)),
                E::RunBudgetOrigin { started_millis, .. } => {
                    check_assert_eq!(*started_millis, CLOCK)
                }
                E::StepStarted { step, attempt, .. } => {
                    check_assert_eq!((*step, *attempt), (StepIdx::ZERO, 1))
                }
                E::StepSucceeded {
                    step,
                    attempt,
                    output,
                    ..
                } => check_assert_eq!(
                    (*step, *attempt, *output),
                    (StepIdx::ZERO, 1, SlotIdx::ZERO)
                ),
                E::SlotWritten {
                    slot,
                    value,
                    taint,
                    extra,
                    ..
                } => {
                    check_assert_eq!((*slot, *taint), (SlotIdx::ZERO, Taint::Clean));
                    check_assert_eq!(value, &postcard::to_allocvec(&SlotValue::I64(17))?);
                    check_condition!(extra.is_none());
                }
                _ => return Err(format!("unexpected journal event {event:?}").into()),
            }
        }
        Ok(())
    }
}

fn replay(case: &Submission<'_>, policy: RuntimePolicy, rows: &mut std::str::Lines<'_>) -> Check {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let config = ShardConfig {
        policy,
        command_queue_capacity: 1,
        max_active_runs: 1,
        step_budget_per_tick: 1,
        ..runtime_config()
    };
    let mut shard = Shard::new_with_journal(config, journal.clone())?;
    let operations: &[&str] = if policy == RuntimePolicy::Strict {
        &["Queue", "MissingArtifact"]
    } else {
        &[
            "Queue",
            "QueueFull",
            "Commit",
            "QueueDuplicate",
            "Duplicate",
            "QueueOther",
            "AtCapacity",
        ]
    };
    for (index, &op) in operations.iter().enumerate() {
        let row = rows.next().ok_or("missing admission transition")?;
        let fields: Vec<_> = row.split('|').collect();
        let &[
            route,
            mode,
            pc,
            name,
            queued,
            live,
            charges,
            tenant,
            writes,
            trace,
        ] = fields.as_slice()
        else {
            return Err(row.to_owned().into());
        };
        check_assert_eq!(
            (route, mode, pc.parse::<usize>()?, name),
            (case.route, format!("{policy:?}").as_str(), index + 1, op)
        );
        let before = shard.run_state_get(RUN).cloned();
        match op {
            "Queue" | "QueueDuplicate" => shard.enqueue(case.command(RUN)?)?,
            "QueueFull" => check_assert_eq!(
                shard.enqueue(case.command(OTHER)?),
                Err(RuntimeError::QueueFull)
            ),
            "Commit" => check_assert_eq!(shard.tick(), Ok(true)),
            "QueueOther" => shard.enqueue(case.command(OTHER)?)?,
            "MissingArtifact" => check_assert_eq!(
                shard.tick(),
                Err(RuntimeError::AdmissionArtifactNotFound {
                    digest: case.workflow.digest()
                })
            ),
            "Duplicate" => check_assert_eq!(shard.tick(), Err(RuntimeError::RunAlreadyExists)),
            "AtCapacity" => check_assert_eq!(
                shard.tick(),
                Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 1 })
            ),
            _ => return Err(op.to_owned().into()),
        }
        if op != "Commit" {
            check_assert_eq!(shard.run_state_get(RUN), before.as_ref());
        }
        check_condition!(shard.run_state_get(OTHER).is_none());
        check_assert_eq!(shard.command_queue_len(), usize::from(queued != "0"));
        check_assert_eq!(
            shard.command_queue_pending_for(RUN),
            u32::from(queued == "1")
        );
        check_assert_eq!(
            shard.command_queue_pending_for(OTHER),
            u32::from(queued == "2")
        );
        check_assert_eq!(shard.active_run_count(), live.parse::<usize>()?);
        check_assert_eq!(
            shard.counters().snapshot().runs_submitted,
            live.parse::<u64>()?
        );
        let cost = |units: &str| -> Check<u64> {
            Ok(case
                .budget
                .max_cost_units
                .checked_mul(units.parse()?)
                .ok_or("quota overflow")?)
        };
        check_assert_eq!(shard.global_cost_usage(), cost(charges)?, "{row}");
        check_assert_eq!(
            shard.usage_snapshot().tenant_cost_usage(TENANT),
            Ok(cost(tenant)?)
        );
        let events = journal.snapshot()?;
        let actual = events
            .iter()
            .map(RuntimeJournalEvent::kind)
            .collect::<Vec<_>>()
            .join(",");
        check_assert_eq!(actual, if writes == "-" { "" } else { writes }, "{row}");
        let history = shard
            .trace_ring()
            .snapshot_for_run(RUN, shard.trace_ring().capacity());
        if live == "1" {
            case.check_live(&shard, &events)?;
        }
        match trace {
            "-" => check_condition!(history.is_empty()),
            "RunSubmitted,StepStarted,SlotWritten" => check_assert_eq!(
                history,
                vec![
                    TraceEvent::RunSubmitted { run: RUN },
                    TraceEvent::StepStarted {
                        run: RUN,
                        step: StepIdx::ZERO
                    },
                    TraceEvent::SlotWritten {
                        run: RUN,
                        slot: SlotIdx::ZERO,
                        value: postcard::to_allocvec(&SlotValue::I64(17))?
                    },
                ]
            ),
            _ => return Err(row.to_owned().into()),
        }
    }
    Ok(())
}

#[test]
fn submission_model_replays_tlc_commands() -> Check {
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(CLOCK);
    let mut rows = include_str!("../../tests/fixtures/submission_commands.txt").lines();
    for route in ROUTES {
        let case = Submission::new(route)?;
        replay(&case, RuntimePolicy::Relaxed, &mut rows)?;
        replay(&case, RuntimePolicy::Strict, &mut rows)?;
    }
    check_assert_eq!(rows.next(), None);
    Ok(())
}
