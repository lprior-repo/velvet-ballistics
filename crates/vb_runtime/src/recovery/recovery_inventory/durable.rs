use super::*;
use crate::journal::StorageRuntimeJournal;
use crate::runtime::Runtime;
use crate::shard::ShardConfig;
use std::{num::NonZeroUsize, sync::Arc};
use vb_core::RuntimePolicy;
use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
use vb_storage::JournalEvent;

type Check<T> = Result<T, Box<dyn std::error::Error>>;

struct Pause {
    seed: RecoveryFrameSeed,
    boundary: RecoveredRunBoundary,
}

pub(super) struct Pauses {
    action: Pause,
    question: Pause,
    pub(super) compared: usize,
}

impl Pauses {
    pub(super) fn open() -> Check<Self> {
        let action = include_str!("../../../tests/fixtures/checkpoint/retry_now.hex");
        let question = include_str!("../../../tests/fixtures/checkpoint/question.hex");
        Ok(Self {
            action: pause(action, Box::from([contract()]))?,
            question: pause(question, Box::default())?,
            compared: 0,
        })
    }

    // The None transitions remove only the live boundary. The held action
    // or asking step must still be present and force the corresponding gap.
    pub(super) fn compare(
        &mut self,
        kind: usize,
        state: RecoveredStepState,
        ticket: bool,
        expected: u32,
    ) -> Case {
        use RecoveredStepState as S;
        let pause = match (kind, state, ticket) {
            (0 | 1, S::Running, true) => &self.action,
            (0 | 2, S::Asking, false) => &self.question,
            _ => return Ok(()),
        };
        let boundary = if kind == 0 {
            RecoveredRunBoundary::none()
        } else {
            pause.boundary
        };
        let refusal = classify_full_recovery_resume(&pause.seed, boundary, &[], None);
        let mask = u32::from(refusal.pending_actions)
            | (u32::from(refusal.pending_asks) << 1)
            | (u32::from(refusal.pending_timers) << 2);
        check_assert_eq!((mask, refusal.is_resumable()), (expected, expected == 0));
        self.compared = self.compared.checked_add(1).ok_or("case count overflow")?;
        Ok(())
    }
}

fn contract() -> ActionContract {
    ActionContract {
        id: ActionId::new(0),
        name: ActionName::from_static_infallible("test-action"),
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::default(),
    }
}

fn plan(hex: &str) -> Check<CompiledWorkflow> {
    let digits: Vec<_> = hex.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let bytes = digits
        .chunks(2)
        .map(|p| Ok(u8::from_str_radix(std::str::from_utf8(p)?, 16)?))
        .collect::<Check<Vec<u8>>>()?;
    Ok(vb_core::workflow::try_from_parts_detected(
        postcard::from_bytes(&bytes)?,
    )?)
}

fn pause(hex: &str, contracts: Box<[ActionContract]>) -> Check<Pause> {
    let plan = plan(hex)?;
    let directory = tempfile::tempdir()?;
    let db = Arc::new(vb_storage::FjallJournal::open(directory.path(), None)?);
    let policy = RuntimePolicy::Strict;
    vb_storage::submit_artifact_with_contracts(&db, &plan, policy, &contracts)?;
    let config = ShardConfig {
        policy,
        ..ShardConfig::default()
    };
    let mut runtime = Runtime::new(
        NonZeroUsize::MIN,
        config,
        StorageRuntimeJournal::shared_strict(Arc::clone(&db)),
    )?;
    let run = RunId::new(43043);
    runtime.submit_direct_with_grants_and_contracts(
        run,
        plan.clone(),
        vb_core::CapabilitySet::empty(),
        contracts,
    )?;
    runtime.tick_all()?;
    let rows = db.events_for_run_full(run)?;
    let RuntimeRecoveryProduct::Resumable(product) = runtime.recover_product(run)? else {
        return Err("strict pause was not resumable".into());
    };
    inspect(&plan, &rows, *product)
}

fn inspect(
    plan: &CompiledWorkflow,
    rows: &[JournalEvent],
    product: ResumableRecoveryProduct,
) -> Check<Pause> {
    let seed = vb_storage::recovery::RecoveryFrameSeedBuilder::new()
        .with_workflow(plan)
        .build(rows)?;
    let command = product.into_recover_command();
    let mut store = vb_core::ValueStore::with_max_slots(plan.resource_contract().max_slots);
    if let Some(metadata) = plan.source_metadata() {
        vb_core::workflow::source_metadata::seed_source_symbols(metadata, &mut store)?;
    }
    check_assert_eq!(command.restored_store, Some(store.checkpoint_v1()));
    let mut bytes = 0_u64;
    for row in rows {
        let size = u64::try_from(postcard::to_allocvec(row)?.len())?;
        bytes = bytes.checked_add(size).ok_or("journal byte overflow")?;
    }
    check_assert_eq!(command.recovered_journal_bytes_written, Some(bytes));
    check_assert_eq!(command.frame.pc(), seed.pc);
    let attempts = command
        .recovered_action_attempts
        .as_deref()
        .ok_or("missing attempts")?;
    let pause = Pause {
        seed,
        boundary: command.boundary,
    };
    pause.check_schedule(rows.last().ok_or("no schedule")?, attempts)?;
    Ok(pause)
}

impl Pause {
    fn check_schedule(&self, row: &JournalEvent, attempts: &[u16]) -> Case {
        let step = self.seed.pc;
        let state = self
            .seed
            .steps
            .iter()
            .find(|entry| entry.step == step)
            .ok_or("missing current step")?
            .state;
        check_assert_eq!(row.seq(), self.seed.summary.last_seq);
        match row {
            JournalEvent::ActionScheduledTicket { ticket, seq, .. } => {
                let held = self
                    .boundary
                    .pending_action_ticket()
                    .ok_or("no live ticket")?;
                check_assert_eq!((held.ticket(), held.event_seq()), (*ticket, *seq));
                check_assert_eq!((ticket.step, state), (step, RecoveredStepState::Running));
                check_assert_eq!(attempts.get(step.as_usize()), Some(&ticket.attempt));
                check_assert_eq!(
                    self.seed.pending_actions.as_slice(),
                    &[RecoveredPendingAction {
                        step,
                        action: ticket.action
                    }]
                );
            }
            JournalEvent::AskScheduledEvent {
                step: scheduled,
                seq,
                ..
            } => {
                let ask = self.boundary.open_ask().ok_or("no open question")?;
                check_assert_eq!((ask.step(), ask.boundary_seq()), (*scheduled, *seq));
                check_assert_eq!((*scheduled, state), (step, RecoveredStepState::Asking));
                check_condition!(self.seed.pending_actions.is_empty());
                check_condition!(attempts.iter().all(|n| *n == 0));
            }
            _ => return Err("unexpected pause".into()),
        }
        Ok(())
    }
}
