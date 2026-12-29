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
    assert_eq!((worker.oversized(), worker.failures()), (1, 0));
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

// Hold a real gate open while continuing to accept durable operator decisions.
// Do not manufacture journal rows or advance the workflow past its pause.
fn worker_more_evidence(world: &mut World) -> Check {
    world.clock.0 += Duration::from_millis(1);
    world.clock.1 += 1;
    timed(world.clock, || -> Check {
        decide(
            world,
            7,
            gate::GateDecision::RequestMoreEvidence,
            "approves",
        )?;
        world.runtime.tick_all()?;
        Ok(())
    })
}

fn worker_measure_restarts(mut world: World, cut: vb_storage::EventSeq) -> Check {
    use CheckpointStartup::{Off, On, Shadow};
    let max_bytes = image::MAX_IMAGE_BYTES;
    let mut full = None;
    for mode in [Off, Shadow { max_bytes }, On { max_bytes }] {
        let mut report = CheckpointReport::default();
        let started = std::time::Instant::now();
        world = reopen_checkpoint(world)?;
        let reopened = started.elapsed();
        timed(world.clock, || {
            world
                .runtime
                .recover_stored_run_with_checkpoint(RUN, mode, &mut report)
        })?;
        let elapsed = started.elapsed();
        eprintln!(
            "worker restart mode={mode:?} reopen_us={} install_us={} total_us={}",
            reopened.as_micros(),
            elapsed.saturating_sub(reopened).as_micros(),
            elapsed.as_micros()
        );
        assert!(report.rejected.is_empty(), "{report:?}");
        assert_eq!(report.selected, (mode != Off).then_some(cut));
        assert_eq!(
            report.shadow_match,
            matches!(mode, Shadow { .. }).then_some(true)
        );
        assert!(world.runtime.shards[0].run_state_contains(RUN));
        let installed = parts(&world);
        if let Some(reference) = &full {
            same(&installed, reference, "worker restart");
        } else {
            full = Some(installed);
        }
    }
    Ok(())
}

#[test]
fn worker_stress_bounded_slices_while_live_gate_advances_then_restart() -> Check {
    let mut world = checkpoint_wait()?;
    timed(world.clock, || open_gate(&world, 7))?;
    timed(world.clock, || world.runtime.tick_all())?;
    for _ in 0..520 {
        worker_more_evidence(&mut world)?;
    }
    let prefix = world.db.events_for_run_full(RUN)?;
    let rows = u64::try_from(prefix.len())?;
    assert!(rows > 512);
    let cut = prefix.last().ok_or("missing gate prefix")?.seq();
    let mut worker = CheckpointWorker::new(rows, image::MAX_IMAGE_BYTES);
    let mut remaining = rows;
    let mut tail = 0;
    loop {
        let started = std::time::Instant::now();
        let outcome = timed(world.clock, || worker.turn(&world.runtime));
        eprintln!(
            "worker turn rows={rows} outcome={outcome:?} elapsed_us={}",
            started.elapsed().as_micros()
        );
        if remaining == 0 {
            assert_eq!(outcome, CheckpointTurn::Stored);
            break;
        }
        let slice = remaining.min(256);
        assert_eq!(outcome, CheckpointTurn::Replayed(slice));
        assert!(world.db.checkpoints(RUN)?.is_empty());
        remaining -= slice;
        worker_more_evidence(&mut world)?;
        tail += 1;
        assert_eq!(
            world.runtime.shards[0].journal_sequence_for(RUN).get(),
            rows + tail
        );
    }
    let stored = world.db.checkpoints(RUN)?;
    let [(key, bytes)] = stored.as_slice() else {
        return Err("expected one image".into());
    };
    assert_eq!(*key, cut);
    let expected = timed(world.clock, || world.runtime.image_of_rows(RUN, &prefix))?
        .ok_or("missing gate pause")?;
    assert_eq!(*bytes, expected.store()?);
    assert_eq!((worker.oversized(), worker.failures()), (0, 0));
    assert_eq!(worker.turn(&world.runtime), CheckpointTurn::Idle);
    worker_measure_restarts(world, cut)
}
