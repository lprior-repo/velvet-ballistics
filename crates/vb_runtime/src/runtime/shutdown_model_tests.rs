use super::fixtures::{accept_workflow, storage, waiting_workflow};
use crate::journal::{QueuedStorageRuntimeJournal, RuntimeJournal, RuntimeJournalEvent};
use crate::runtime::tlc_paths::{Check, replay};
use crate::runtime::{Runtime, ShutdownPhase};
use crate::{RuntimeError, RuntimeResult};
use std::num::NonZeroUsize;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use vb_core::RunId;
use vb_core::ids::{ActionId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow, node};
use vb_storage::{EventSeq, JournalEvent, JournalWriterFlushReport, JournalWriterQueue};

const RUNS: [RunId; 2] = [RunId::new(780), RunId::new(781)];

/// The queued journal, able to refuse a cancel row or a flush.
struct FaultyJournal {
    inner: QueuedStorageRuntimeJournal,
    refuse_cancel: AtomicBool,
    refuse_flush: AtomicBool,
}

fn disk_error() -> RuntimeError {
    RuntimeError::from(vb_storage::JournalError::StrictDurabilityFailed)
}

impl RuntimeJournal for FaultyJournal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.inner.durability_profile()
    }
    fn append(&self, event: RuntimeJournalEvent) -> RuntimeResult<()> {
        self.inner.append(event)
    }
    fn append_sequenced(&self, event: RuntimeJournalEvent, seq: EventSeq) -> RuntimeResult<()> {
        self.append_sequenced_batch(&[event], seq)
    }
    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
    ) -> RuntimeResult<()> {
        let cancels = events
            .iter()
            .any(|event| matches!(event, RuntimeJournalEvent::RunCancelled { .. }));
        if cancels && self.refuse_cancel.load(Ordering::SeqCst) {
            return Err(disk_error());
        }
        self.inner.append_sequenced_batch(events, seq)
    }
    fn append_admission_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
        inputs: vb_storage::RunInputsRecord,
    ) -> RuntimeResult<()> {
        self.inner.append_admission_batch(events, seq, inputs)
    }
    fn probe(&self) -> RuntimeResult<()> {
        self.inner.probe()
    }
    fn storage_journal(&self) -> Option<Arc<vb_storage::FjallJournal>> {
        self.inner.storage_journal()
    }
    fn convert_to_storage_event(
        &self,
        event: RuntimeJournalEvent,
        seq: EventSeq,
    ) -> RuntimeResult<JournalEvent> {
        self.inner.convert_to_storage_event(event, seq)
    }
    fn write_out_queued(&self) -> RuntimeResult<JournalWriterFlushReport> {
        if self.refuse_flush.load(Ordering::SeqCst) {
            return Err(disk_error());
        }
        self.inner.write_out_queued()
    }
    fn drain_for_shutdown(&self) -> RuntimeResult<JournalWriterFlushReport> {
        if self.refuse_flush.load(Ordering::SeqCst) {
            return Err(disk_error());
        }
        self.inner.drain_for_shutdown()
    }
}

struct Server {
    runtime: Runtime,
    journal: Arc<FaultyJournal>,
    queue: Arc<JournalWriterQueue>,
    cost: u64,
    _dir: tempfile::TempDir,
}

/// Waits, then calls an action, so the run holds a timer and quota.
fn workflow() -> Check<CompiledWorkflow> {
    let mut parts = waiting_workflow()?.to_parts();
    let mut nodes = parts.nodes.into_vec();
    nodes.pop();
    nodes.push(node(
        StepIdx::new(2),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(3)),
    ));
    nodes.push(node(
        StepIdx::new(3),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    ));
    parts.nodes = nodes.into_boxed_slice();
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

fn two_waiting_shards() -> Check<Server> {
    use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
    let (dir, db, queue) = storage()?;
    let journal = Arc::new(FaultyJournal {
        inner: QueuedStorageRuntimeJournal::journaled(db.clone(), queue.clone()),
        refuse_cancel: AtomicBool::new(false),
        refuse_flush: AtomicBool::new(false),
    });
    let config = crate::shard::ShardConfig {
        policy: vb_core::policy::RuntimePolicy::Journaled,
        ..Default::default()
    };
    let shards = NonZeroUsize::new(2).ok_or("two shards")?;
    let mut runtime = Runtime::new(shards, config, journal.clone())?;
    let workflow = workflow()?;
    let contract = ActionContract {
        id: ActionId::new(0),
        name: ActionName::new("shutdown-model-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::default(),
    };
    accept_workflow(&db, &workflow, std::slice::from_ref(&contract))?;
    for run in RUNS {
        runtime.submit_direct_with_grants_and_contracts(
            run,
            workflow.clone(),
            vb_core::capability::CapabilitySet::empty(),
            Box::from([contract.clone()]),
        )?;
    }
    check_assert_eq!(runtime.tick_all(), Ok(true));
    let charged = runtime.global_cost_usage();
    check_condition!(charged > 0);
    Ok(Server {
        runtime,
        journal,
        queue,
        cost: charged / 2,
        _dir: dir,
    })
}

fn stop(server: &mut Server, fault: &str) -> Check<String> {
    let journal = &server.journal;
    journal
        .refuse_cancel
        .store(fault == "append", Ordering::SeqCst);
    journal
        .refuse_flush
        .store(fault == "flush", Ordering::SeqCst);
    // A ledger that holds less than the shards charged refuses their release.
    let missing = match fault {
        "quota0" => server.cost * 2,
        "quota1" => server.cost,
        _ => 0,
    };
    server.runtime.quota.release(None, missing)?;
    let result = server.runtime.shutdown_graceful();
    server.runtime.quota.reserve(None, missing)?;
    server.journal.refuse_cancel.store(false, Ordering::SeqCst);
    server.journal.refuse_flush.store(false, Ordering::SeqCst);
    Ok(match result.map_err(|failure| failure.phase()) {
        Ok(_) => "Down".to_owned(),
        Err(ShutdownPhase::ShardDrain { shard }) => format!("Shard{shard}"),
        Err(ShutdownPhase::JournalDrain) => "Journal".to_owned(),
        Err(ShutdownPhase::QuotaRelease) => "Quota".to_owned(),
    })
}

fn cancel(server: &Server, shard: &str) -> Check<String> {
    let run = RUNS[shard.parse::<usize>()?];
    match server.runtime.cancel_run_from_ipc(run) {
        Ok(()) => Ok("Accepted".to_owned()),
        Err(RuntimeError::ShutdownInProgress) => Ok("Refused".to_owned()),
        Err(error) => Err(error.into()),
    }
}

fn step(mut server: Server, op: &str) -> Check<(Server, String)> {
    let reply = if let Some(fault) = op.strip_prefix("stop-") {
        stop(&mut server, fault)?
    } else {
        cancel(
            &server,
            op.strip_prefix("cancel").ok_or("unknown operation")?,
        )?
    };
    let shards: Vec<String> = RUNS
        .into_iter()
        .zip(&server.runtime.shards)
        .map(|(run, shard)| {
            format!(
                "{}{}{}{}",
                u8::from(shard.run_state_contains(run)),
                u8::from(shard.pending_timer_contains(run)),
                u8::from(shard.charged_quotas.contains_key(&run)),
                shard.command_queue.len(),
            )
        })
        .collect();
    let backlog = server.queue.pending_profile_counts()?.journaled > 0;
    let seen = format!("{reply}|{}|{}", shards.join("|"), u8::from(backlog));
    Ok((server, seen))
}

#[test]
fn shutdown_custody_replays_every_tlc_path() -> Check {
    let rows = include_str!("../../tests/fixtures/shutdown_custody.txt");
    check_assert_eq!(replay(rows, two_waiting_shards, step)?, 123);
    Ok(())
}
