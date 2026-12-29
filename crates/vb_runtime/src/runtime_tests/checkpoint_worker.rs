use crate::runtime::{CheckpointTurn, CheckpointWorker};

fn checkpoint_wait() -> Check<World> {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let plan = load(PLANS[0].1)?;
    let mut world = submitted(&plan)?;
    turn(&mut world, &plan, 0)?;
    Ok(world)
}

#[test]
fn worker_stores_only_the_synced_pause_and_never_changes_the_journal() -> Check {
    let world = checkpoint_wait()?;
    let rows = world.db.events_for_run_full(RUN)?;
    let count = u64::try_from(rows.len())?;
    let expected = timed(world.clock, || world.runtime.image_of_rows(RUN, &rows))?
        .ok_or("expected a wait pause")?;
    let cap = image::MAX_IMAGE_BYTES;
    let step = |worker: &mut CheckpointWorker| timed(world.clock, || worker.turn(&world.runtime));
    assert_eq!(step(&mut CheckpointWorker::default()), CheckpointTurn::Idle);
    assert_eq!(
        step(&mut CheckpointWorker::new(count + 1, cap)),
        CheckpointTurn::Idle
    );
    let mut worker = CheckpointWorker::new(count, cap);
    assert_eq!(step(&mut worker), CheckpointTurn::Replayed(count));
    assert!(world.db.checkpoints(RUN)?.is_empty());
    assert_eq!(step(&mut worker), CheckpointTurn::Stored);
    assert_eq!(step(&mut worker), CheckpointTurn::Idle);
    assert_eq!(
        world.db.checkpoints(RUN)?,
        vec![(expected.covers().last, expected.store()?)]
    );
    assert_eq!(world.db.events_for_run_full(RUN)?, rows);
    Ok(())
}

#[test]
fn worker_defers_unsynced_rows_and_skips_oversize_until_next_interval() -> Check {
    let mut world = checkpoint_wait()?;
    let rows = world.db.events_for_run_full(RUN)?;
    let count = u64::try_from(rows.len())?;
    let mut worker = CheckpointWorker::new(1, 1);
    // Model the shard's cursor getting ahead of the durable queue.
    world.runtime.shards[0].seed_journal_sequence(RUN, vb_storage::EventSeq::new(count + 1))?;
    assert_eq!(worker.turn(&world.runtime), CheckpointTurn::Idle);
    world.runtime.shards[0].seed_journal_sequence(RUN, vb_storage::EventSeq::new(count))?;
    let step = |worker: &mut CheckpointWorker| timed(world.clock, || worker.turn(&world.runtime));
    assert_eq!(step(&mut worker), CheckpointTurn::Replayed(count));
    assert_eq!(step(&mut worker), CheckpointTurn::TooLarge);
    assert_eq!(step(&mut worker), CheckpointTurn::Idle);
    assert!(world.db.checkpoints(RUN)?.is_empty());
    Ok(())
}

#[test]
fn worker_cannot_resurrect_a_checkpoint_after_completion() -> Check {
    let mut world = checkpoint_wait()?;
    let mut worker = CheckpointWorker::new(1, image::MAX_IMAGE_BYTES);
    let first = timed(world.clock, || worker.turn(&world.runtime));
    assert!(matches!(first, CheckpointTurn::Replayed(_)));
    let plan = load(PLANS[0].1)?;
    for _ in 0..TURNS {
        if !world.runtime.shards[0].run_state_contains(RUN) {
            break;
        }
        turn(&mut world, &plan, 0)?;
    }
    assert!(!world.runtime.shards[0].run_state_contains(RUN));
    assert_eq!(worker.turn(&world.runtime), CheckpointTurn::Discarded);
    assert!(world.db.checkpoints(RUN)?.is_empty());
    Ok(())
}
