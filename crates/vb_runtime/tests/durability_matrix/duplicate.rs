use super::*;
use vb_runtime::{RuntimeError, journal::QueuedStorageRuntimeJournal};
use vb_storage::{EventSeq, FjallJournal, JournalWriterQueue, StorageLimits};

type Check = Result<(), Box<dyn std::error::Error>>;

fn submit(shard: &Shard, run: RunId, workflow: vb_core::CompiledWorkflow) -> Check {
    shard.enqueue(ShardCommand::SubmitWithContracts {
        run,
        workflow,
        caps: CapabilitySet::empty(),
        action_contracts: Box::new([]),
    })?;
    Ok(())
}

fn fixture() -> Result<vb_core::CompiledWorkflow, Box<dyn std::error::Error>> {
    let mut parts = finished_workflow().ok_or("finished workflow")?.to_parts();
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
    Ok(vb_core::CompiledWorkflow::try_from_parts(parts)?)
}

fn duplicate(fresh: bool, flush: bool) -> Check {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let queue = Arc::new(JournalWriterQueue::new(64, 16, StorageLimits::DEFAULT)?);
    let adapter = Arc::new(QueuedStorageRuntimeJournal::journaled(
        db.clone(),
        queue.clone(),
    ));
    let workflow = fixture()?;
    let config = ShardConfig {
        policy: vb_core::RuntimePolicy::Journaled,
        ..small_config()
    };
    vb_storage::submit_artifact_with_contracts(&db, &workflow, config.policy, &[])?;
    let mut shard = Shard::new_with_journal(config, adapter.clone())?;
    let run = RunId::new(246);
    submit(&shard, run, workflow.clone())?;
    check_condition!(shard.tick()?);
    check_condition!(shard.terminal_runs_contains(run));
    check_condition!(queue.pending_high_water_for_run(run)?.is_some());
    check_condition!(db.get_event_bytes(run, EventSeq::ZERO)?.is_none());
    if flush {
        queue.drain_all(&db)?;
    }
    if fresh {
        shard = Shard::new_with_journal(config, adapter)?;
    }
    assert_refusal(&mut shard, run, workflow, &db, &queue, flush)
}

fn assert_refusal(
    shard: &mut Shard,
    run: RunId,
    workflow: vb_core::CompiledWorkflow,
    db: &FjallJournal,
    queue: &JournalWriterQueue,
    flush: bool,
) -> Check {
    let terminal = shard.terminal_runs_contains(run);
    let submitted = shard.counters().snapshot().runs_submitted;
    let rows = db.events_for_run(run)?;
    let first = db.get_event_bytes(run, EventSeq::ZERO)?;
    check_assert_eq!(first.is_some(), flush);
    let usage = shard.usage_snapshot();
    let pending = queue.pending_events()?;
    submit(shard, run, workflow)?;
    check_assert_eq!(shard.tick(), Err(RuntimeError::RunAlreadyExists));
    check_assert_eq!(shard.terminal_runs_contains(run), terminal);
    check_assert_eq!(shard.counters().snapshot().runs_submitted, submitted);
    check_assert_eq!(db.events_for_run(run)?, rows);
    check_assert_eq!(shard.usage_snapshot(), usage);
    check_assert_eq!(queue.pending_events()?, pending);
    check_assert_eq!(db.get_event_bytes(run, EventSeq::ZERO)?, first);
    Ok(())
}

#[test]
fn terminal_duplicate_before_flush() -> Check {
    duplicate(false, false)
}
#[test]
fn queued_duplicate_without_terminal_cache() -> Check {
    duplicate(true, false)
}
#[test]
fn persisted_duplicate_on_fresh_shard() -> Check {
    duplicate(true, true)
}
