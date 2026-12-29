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

fn duplicate(fresh: bool, flush: bool) -> Check {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let queue = Arc::new(JournalWriterQueue::new(64, 16, StorageLimits::DEFAULT)?);
    let adapter = Arc::new(QueuedStorageRuntimeJournal::journaled(
        db.clone(),
        queue.clone(),
    ));
    let mut parts = finished_workflow().ok_or("finished workflow")?.to_parts();
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
    let workflow = vb_core::CompiledWorkflow::try_from_parts(parts)?;
    let config = ShardConfig {
        policy: vb_core::RuntimePolicy::Journaled,
        ..small_config()
    };
    vb_storage::submit_artifact_with_contracts(&db, &workflow, config.policy, &[])?;
    let mut shard = Shard::new_with_journal(config, adapter.clone())?;
    let run = RunId::new(246);
    submit(&shard, run, workflow.clone())?;
    assert!(shard.tick()?);
    assert!(shard.terminal_runs_contains(run));
    assert!(queue.pending_high_water_for_run(run)?.is_some());
    assert!(db.get_event_bytes(run, EventSeq::ZERO)?.is_none());
    if flush {
        queue.drain_all(&db)?;
    }
    if fresh {
        shard = Shard::new_with_journal(config, adapter)?;
    }
    let first = db.get_event_bytes(run, EventSeq::ZERO)?;
    assert_eq!(first.is_some(), flush);
    let usage = shard.usage_snapshot();
    let pending = queue.pending_events()?;
    submit(&shard, run, workflow.clone())?;
    assert_eq!(shard.tick(), Err(RuntimeError::RunAlreadyExists));
    assert_eq!(shard.terminal_runs_contains(run), !fresh);
    assert_eq!(shard.usage_snapshot(), usage);
    assert_eq!(queue.pending_events()?, pending);
    assert_eq!(db.get_event_bytes(run, EventSeq::ZERO)?, first);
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
fn persisted_duplicate_after_restart() -> Check {
    duplicate(true, true)
}
