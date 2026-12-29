use crate::journal::RuntimeJournal;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use vb_core::action::{
    ActionContract, ActionName, ActionOutputReady, Idempotency, RetrySafety, SideEffect,
};
use vb_core::action_pack::{CapabilityScopeSpec, RecoveryClass};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{ActionId, ConstIdx, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::policy::RuntimePolicy;
use vb_core::value::ConstValue;
use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts};
use vb_storage::executor::{ExecutorCatalog, FjallRegister, RegisterReceipt};
use vb_storage::{FjallJournal, JournalEvent};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
type Row = [&'static str; 9];

struct Fixture {
    _journal_dir: tempfile::TempDir,
    _register_dir: tempfile::TempDir,
    journal: Arc<FjallJournal>,
    offers: Arc<Mutex<Vec<&'static str>>>,
    catalog: Arc<ExecutorCatalog>,
    artifact: vb_storage::AcceptedArtifact,
    scope: CapabilityScopeSpec,
    register: FjallRegister,
    shard: crate::shard::Shard,
    next_run: u64,
}

impl Fixture {
    fn new() -> Check<Self> {
        let journal_dir = tempfile::tempdir()?;
        let journal = Arc::new(FjallJournal::open(journal_dir.path(), None)?);
        let catalog = Arc::new(ExecutorCatalog::run_registered_conformance()?);
        let contract = action_contract()?;
        let scope = CapabilityScopeSpec {
            namespace: 15,
            key: 29,
        };
        let pack = catalog.register_pack(&contract, scope, RecoveryClass::ReconcileReceipt)?;
        let workflow = action_workflow()?;
        let artifact = catalog.submit_artifact(
            &journal,
            &workflow,
            RuntimePolicy::Strict,
            std::slice::from_ref(&contract),
            std::slice::from_ref(&pack),
        )?;
        let register_dir = tempfile::tempdir()?;
        let register = FjallRegister::open(register_dir.path(), 64)?;
        let offers = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&offers);
        let shared_journal =
            crate::runtime::batch_port::intercept(&journal, move |inner, batch, seq| {
                log.lock()
                    .map_err(|_| crate::RuntimeError::JournalPoisoned)?
                    .extend(batch.iter().map(crate::journal::RuntimeJournalEvent::kind));
                inner.append_sequenced_batch(batch, seq)
            });
        let store = crate::admission::StorageArtifactStore::with_catalog(
            Arc::clone(&journal),
            Some(Arc::clone(&catalog)),
        );
        let shard = crate::shard::Shard::new_with_journal_and_artifact_store(
            strict_config(),
            shared_journal,
            Arc::new(store),
        )?;
        Ok(Self {
            _journal_dir: journal_dir,
            offers,
            _register_dir: register_dir,
            journal,
            catalog,
            artifact,
            scope,
            register,
            shard,
            next_run: 70_000,
        })
    }

    fn start_run(&mut self) -> Check<(RunId, vb_core::action::ActionTicket)> {
        let run = RunId::new(self.next_run);
        self.next_run = self.next_run.checked_add(1).ok_or("run id overflow")?;
        let contract = action_contract()?;
        let capability = contract
            .required_capabilities
            .first()
            .ok_or("registered action capability missing")?
            .clone();
        self.shard
            .enqueue(crate::shard::ShardCommand::SubmitWithInputsAndContracts {
                run,
                workflow: action_workflow()?,
                inputs: Box::from([]),
                caps: CapabilitySet::from_grants(Box::from([capability])),
                action_contracts: Box::from([contract]),
            })?;
        if !self.shard.tick()? {
            return Err("registered action submission did not make progress".into());
        }
        let ticket = self
            .shard
            .pending_action_get(run)
            .ok_or("registered action ticket missing after submission")?;
        Ok((run, ticket))
    }

    fn output(&self, ticket: vb_core::action::ActionTicket) -> Check<ActionOutputReady> {
        Ok(self.shard.registered_action_context(ticket)?.output)
    }

    fn receipt(&mut self, ticket: vb_core::action::ActionTicket) -> Check<RegisterReceipt> {
        let grant = self
            .catalog
            .issue_register_grant(&self.artifact, ticket, self.scope)?;
        Ok(self.register.execute(&grant, ticket, 42)?)
    }

    fn record_codes(&self, run: RunId) -> Check<Vec<String>> {
        Ok(self
            .journal
            .events_for_run_full(run)?
            .iter()
            .map(JournalEvent::record_kind)
            .map(|kind| format!("{kind:?}"))
            .collect())
    }

    fn deliver(
        &mut self,
        ticket: vb_core::action::ActionTicket,
        receipt: RegisterReceipt,
        output: ActionOutputReady,
    ) -> Check<&'static str> {
        self.shard
            .enqueue(crate::shard::ShardCommand::RegisteredActionCompleted {
                ticket,
                receipt,
                output,
            })?;
        runtime_result(self.shard.tick())
    }
}

fn action_contract() -> Check<ActionContract> {
    let action = ActionId::new(0);
    Ok(ActionContract {
        id: action,
        name: ActionName::new("registered_delivery")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 64,
        max_output_bytes: 64,
        timeout_ms: 1_000,
        idempotency: Idempotency::IdempotentExternal,
        side_effect: SideEffect::Writes,
        retry_safety: RetrySafety::KeyRequired,
        required_capabilities: Box::from([Capability::new("velvet.register.write".into(), action)]),
    })
}

fn action_workflow() -> Check<CompiledWorkflow> {
    let set = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let action = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(2)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(1),
        },
        None,
        None,
    );
    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("registered_delivery_action_then_finish"),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: Box::from([set, action, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(42)]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    let canonical = postcard::to_allocvec(&parts)?;
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&canonical).into());
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

fn strict_config() -> crate::shard::ShardConfig {
    crate::shard::ShardConfig {
        command_queue_capacity: 256,
        trace_capacity: 256,
        step_budget_per_tick: 8,
        max_active_runs: 128,
        max_open_gates: 1024,
        policy: RuntimePolicy::Strict,
    }
}

fn runtime_result(result: crate::RuntimeResult<bool>) -> Check<&'static str> {
    match result {
        Ok(true) => Ok("Ok"),
        Ok(false) => Ok("NoProgress"),
        Err(crate::RuntimeError::RunNotFound) => Ok("RunNotFound"),
        Err(crate::RuntimeError::InvalidActionCompletion) => Ok("InvalidActionCompletion"),
        Err(crate::RuntimeError::StaleAttempt { .. }) => Ok("StaleAttempt"),
        Err(crate::RuntimeError::StaleFencingToken { .. }) => Ok("StaleFencingToken"),
        Err(error) => Err(format!("unexpected runtime result: {error:?}").into()),
    }
}

fn decode_codes(code: &str) -> Vec<&str> {
    if code == "-" {
        Vec::new()
    } else {
        code.split(',').collect()
    }
}

fn rekey_attempt(
    mut ticket: vb_core::action::ActionTicket,
    attempt: u16,
) -> vb_core::action::ActionTicket {
    ticket.run_attempt = attempt;
    ticket.idempotency_key = vb_core::action::compute_action_idempotency_key(
        ticket.run,
        ticket.run_attempt,
        ticket.seq,
        ticket.action,
    );
    ticket
}

fn replay_row(fixture: &mut Fixture, row: Row) -> Check {
    let [
        op,
        authority,
        receipt_kind,
        expected_result,
        offered,
        accepted,
        expected_pending,
        expected_state,
        expected_journal,
    ] = row;
    let (run, mut ticket) = fixture.start_run()?;
    let initial = fixture.record_codes(run)?;
    let output = fixture.output(ticket)?;
    let effects_before = fixture.register.effect_count()?;
    let receipt = match receipt_kind {
        "Valid" => Some(fixture.receipt(ticket)?),
        "Wrong" => {
            let (_, other_ticket) = fixture.start_run()?;
            Some(fixture.receipt(other_ticket)?)
        }
        "Missing" | "N/A" => None,
        other => return Err(format!("unknown registered receipt state {other}").into()),
    };
    let effects_after_receipt = fixture.register.effect_count()?;
    let expected_delta = if matches!(receipt_kind, "Valid" | "Wrong") {
        1
    } else {
        0
    };
    if effects_after_receipt - effects_before != expected_delta {
        return Err(
            format!("registry side effect delta disagrees with receipt state: {row:?}").into(),
        );
    }

    if op == "Duplicate" {
        let registered_receipt = receipt
            .as_ref()
            .ok_or("duplicate needs a durable receipt")?
            .clone();
        if fixture.deliver(ticket, registered_receipt, output)? != "Ok" {
            return Err("initial registered completion did not commit".into());
        }
    }

    let target_run = match authority {
        "Current" | "StaleAttempt" | "StaleFence" => run,
        "MissingRun" => RunId::new(run.get().checked_add(100_000).ok_or("run id overflow")?),
        other => return Err(format!("unknown registered authority {other}").into()),
    };
    if authority == "StaleAttempt" {
        let state = fixture
            .shard
            .run_state_get_mut(run)
            .ok_or("run state missing")?;
        state.run_attempt = std::num::NonZeroU16::new(2).ok_or("invalid attempt")?;
        let current = rekey_attempt(ticket, 2);
        if fixture.shard.pending_action_insert(run, current)? != Some(ticket) {
            return Err("stale-authority fixture did not replace pending ticket".into());
        }
    } else if authority == "StaleFence" {
        ticket.fencing_token = ticket
            .fencing_token
            .checked_add(1)
            .ok_or("fence token overflow")?;
    }
    ticket.run = target_run;

    let before = fixture.record_codes(run)?;
    fixture.offers.lock().map_err(|_| "offer lock")?.clear();
    let actual_result = match op {
        "Registered" | "Duplicate" => fixture.deliver(
            ticket,
            receipt.ok_or("registered completion requires receipt")?,
            output,
        )?,
        "Legacy" => {
            fixture
                .shard
                .enqueue(crate::shard::ShardCommand::ActionCompletedLegacy {
                    run: target_run,
                    step: ticket.step,
                })?;
            runtime_result(fixture.shard.tick())?
        }
        "Reconcile" => match fixture.shard.registered_action_context(ticket) {
            Err(crate::RuntimeError::RunNotFound) => "RunNotFound",
            Err(crate::RuntimeError::StaleAttempt { .. }) => "StaleAttempt",
            Err(crate::RuntimeError::StaleFencingToken { .. }) => "StaleFencingToken",
            Err(crate::RuntimeError::InvalidActionCompletion) => "InvalidActionCompletion",
            Err(error) => {
                return Err(format!("unexpected registered authority result: {error:?}").into());
            }
            Ok(_) => {
                let grant = fixture.catalog.issue_register_grant(
                    &fixture.artifact,
                    ticket,
                    fixture.scope,
                )?;
                match fixture.register.reconcile(&grant, ticket, 42) {
                    Err(vb_storage::executor::ExecutorError::ReceiptMissing) => "ReceiptMissing",
                    Ok(_) => return Err("missing-receipt reconciliation found a receipt".into()),
                    Err(error) => {
                        return Err(format!("unexpected reconciliation result: {error:?}").into());
                    }
                }
            }
        },
        other => return Err(format!("unknown registered operation {other}").into()),
    };
    if actual_result != expected_result {
        return Err(
            format!("result {actual_result} does not match {expected_result}: {row:?}").into(),
        );
    }

    check_assert_eq!(
        *fixture.offers.lock().map_err(|_| "offer lock")?,
        decode_codes(offered),
        "{row:?}"
    );
    let after = fixture.record_codes(run)?;
    check_condition!(
        after.starts_with(&before) && before.starts_with(&initial),
        "{row:?}"
    );
    check_assert_eq!(after[before.len()..], decode_codes(accepted), "{row:?}");
    check_assert_eq!(
        after[initial.len()..],
        decode_codes(expected_journal),
        "{row:?}"
    );

    if (fixture.shard.pending_action_get(run).is_some()) != (expected_pending == "1")
        || fixture.shard.run_state_contains(run) != (expected_state == "Pending")
    {
        return Err(format!("pending or live run state mismatch: {row:?}").into());
    }
    let state_name = if fixture.shard.terminal_runs_contains(run) {
        "Finished"
    } else {
        "Pending"
    };
    if state_name != expected_state {
        return Err(format!("terminal run state mismatch: {row:?}").into());
    }
    if fixture.register.effect_count()? != effects_after_receipt {
        return Err(
            format!("completion duplicated or changed registered side effect: {row:?}").into(),
        );
    }
    Ok(())
}

#[test]
fn registered_model_replays_tlc_receipts() -> Check {
    let mut fixture = Fixture::new()?;
    let mut unique = BTreeSet::new();
    for line in include_str!("../../../tests/fixtures/registered_delivery.txt")
        .lines()
        .filter(|line| !line.starts_with("Cold|") && !line.starts_with("Lost|"))
    {
        let row: Row = line
            .split('|')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| format!("invalid registered-delivery fixture row: {line}"))?;
        check_condition!(unique.insert(row));
        replay_row(&mut fixture, row)?;
    }
    check_assert_eq!(unique.len(), 17);
    Ok(())
}
