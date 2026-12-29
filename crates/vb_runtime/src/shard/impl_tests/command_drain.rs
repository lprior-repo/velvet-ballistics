use super::{Shard, ShardCommand, ShardConfig, ShutdownDrain};
use crate::journal::QueuedStorageRuntimeJournal;
use std::sync::Arc;
use vb_core::{RunId, capability::CapabilitySet, policy::RuntimePolicy};
use vb_storage::{JournalEvent, JournalWriterQueue, StorageLimits};

use vb_core::{ids::WorkflowDigest, workflow::CompiledWorkflow};
use vb_storage::FjallJournal;

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn command_drain_replays_exact_capacity() -> Check {
    let mut cases = Vec::new();
    for row in include_str!("../../../tests/fixtures/command_drain.txt").lines() {
        let [seed, commands, written, pending]: [&str; 4] = row
            .split('|')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| row.to_owned())?;
        replay(
            seed.parse()?,
            commands.parse()?,
            written.parse()?,
            pending.parse()?,
        )?;
        cases.push((seed.parse::<usize>()?, commands.parse::<usize>()?));
    }
    check_assert_eq!(
        cases,
        (0..=1)
            .flat_map(|seed| (0..=3).map(move |n| (seed, n)))
            .collect::<Vec<_>>()
    );
    Ok(())
}

fn waiting_workflow() -> Check<CompiledWorkflow> {
    let mut parts = crate::shard::tests::timed_wait_then_finish_workflow()
        .ok_or("wait workflow")?
        .to_parts();
    parts.constants = Box::from([vb_core::value::ConstValue::I64(1_000_000)]);
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest =
        WorkflowDigest::from_bytes(*blake3::hash(&postcard::to_allocvec(&parts)?).as_bytes());
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

fn suspend(journal: &Arc<FjallJournal>, runs: &[RunId]) -> Check<Shard> {
    let setup = Arc::new(JournalWriterQueue::new(128, 2, StorageLimits::DEFAULT)?);
    let config = ShardConfig {
        policy: RuntimePolicy::Journaled,
        ..Default::default()
    };
    let port = QueuedStorageRuntimeJournal::journaled(journal.clone(), setup.clone());
    let mut shard = Shard::new_with_journal(config, Arc::new(port))?;
    let workflow = waiting_workflow()?;
    vb_storage::submit_artifact_with_contracts(journal, &workflow, RuntimePolicy::Journaled, &[])?;
    for &run in runs {
        shard.enqueue(ShardCommand::Submit {
            run,
            workflow: workflow.clone(),
            caps: CapabilitySet::empty(),
        })?;
        check_condition!(shard.tick()?);
        setup.drain_all(journal)?;
        check_condition!(shard.pending_timer_get(run).is_some());
    }
    Ok(shard)
}

fn replay(seed: usize, commands: usize, written: usize, pending: usize) -> Check {
    let dir = tempfile::tempdir()?;
    let journal = Arc::new(FjallJournal::open(dir.path(), None)?);
    let all = (900..901 + u64::try_from(seed + commands)?)
        .map(RunId::new)
        .collect::<Vec<_>>();
    let mut shard = suspend(&journal, &all)?;
    let (&survivor, runs) = all.split_first().ok_or("missing survivor")?;
    let timer = shard.pending_timer_get(survivor).ok_or("missing timer")?;
    // Only the setup submissions need multi-row batches. Each cancel fills one slot.
    let queue = Arc::new(JournalWriterQueue::new(1, 1, StorageLimits::DEFAULT)?);
    shard.journal = Arc::new(QueuedStorageRuntimeJournal::journaled(
        journal.clone(),
        queue.clone(),
    ));
    for (index, &run) in runs.iter().enumerate() {
        shard.enqueue(ShardCommand::IpcCancel { run })?;
        if index < seed {
            check_condition!(shard.tick()?);
        }
    }
    check_assert_eq!(queue.pending_profile_counts()?.journaled, seed);
    check_assert_eq!(shard.command_queue.len(), commands);
    check_assert_eq!(
        shard.drain_queued_commands()?,
        ShutdownDrain {
            commands,
            rows: written
        }
    );
    check_assert_eq!(shard.command_queue.len(), 0);
    check_assert_eq!(shard.drain_queued_commands()?, ShutdownDrain::default());
    check_assert_eq!(queue.pending_profile_counts()?.journaled, pending);
    check_assert_eq!(shard.pending_timer_get(survivor), Some(timer));
    check_rows(&shard, &journal, &queue, runs, written)
}

fn check_rows(
    shard: &Shard,
    journal: &FjallJournal,
    queue: &JournalWriterQueue,
    runs: &[RunId],
    written: usize,
) -> Check {
    let held = queue.pending_events()?;
    check_assert_eq!(
        held.iter().map(JournalEvent::run_id).collect::<Vec<_>>(),
        runs.get(written..).ok_or("excess rows")?
    );
    for (index, &run) in runs.iter().enumerate() {
        check_assert_eq!(shard.pending_timer_get(run), None);
        check_assert_eq!(
            matches!(
                journal.events_for_run(run)?.last(),
                Some(JournalEvent::RunCancelled { .. })
            ),
            index < written
        );
    }
    queue.drain_all(journal)?;
    for &run in runs {
        check_assert_eq!(
            journal
                .events_for_run(run)?
                .iter()
                .filter(|e| matches!(e, JournalEvent::RunCancelled { .. }))
                .count(),
            1
        );
    }
    Ok(())
}
