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
    check_assert_eq!(step(&mut CheckpointWorker::default()), CheckpointTurn::Idle);
    check_assert_eq!(
        step(&mut CheckpointWorker::new(count + 1, cap)),
        CheckpointTurn::Idle
    );
    let mut worker = CheckpointWorker::new(count, cap);
    check_assert_eq!(step(&mut worker), CheckpointTurn::Replayed(count));
    check_condition!(world.db.checkpoints(RUN)?.is_empty());
    check_assert_eq!(step(&mut worker), CheckpointTurn::Stored);
    check_assert_eq!(step(&mut worker), CheckpointTurn::Idle);
    check_assert_eq!(
        world.db.checkpoints(RUN)?,
        vec![(expected.covers().last, expected.store()?)]
    );
    check_assert_eq!(world.db.events_for_run_full(RUN)?, rows);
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
    check_assert_eq!(worker.turn(&world.runtime), CheckpointTurn::Idle);
    world.runtime.shards[0].seed_journal_sequence(RUN, vb_storage::EventSeq::new(count))?;
    let step = |worker: &mut CheckpointWorker| timed(world.clock, || worker.turn(&world.runtime));
    check_assert_eq!(step(&mut worker), CheckpointTurn::Replayed(count));
    check_assert_eq!(step(&mut worker), CheckpointTurn::TooLarge);
    check_assert_eq!(step(&mut worker), CheckpointTurn::Idle);
    check_assert_eq!((worker.oversized(), worker.failures()), (1, 0));
    check_condition!(world.db.checkpoints(RUN)?.is_empty());
    Ok(())
}

#[test]
fn worker_cannot_resurrect_a_checkpoint_after_completion() -> Check {
    let mut world = checkpoint_wait()?;
    let mut worker = CheckpointWorker::new(1, image::MAX_IMAGE_BYTES);
    let first = timed(world.clock, || worker.turn(&world.runtime));
    check_condition!(matches!(first, CheckpointTurn::Replayed(_)));
    let plan = load(PLANS[0].1)?;
    for _ in 0..TURNS {
        if !world.runtime.shards[0].run_state_contains(RUN) {
            break;
        }
        turn(&mut world, &plan, 0)?;
    }
    check_condition!(!world.runtime.shards[0].run_state_contains(RUN));
    check_assert_eq!(worker.turn(&world.runtime), CheckpointTurn::Discarded);
    check_condition!(world.db.checkpoints(RUN)?.is_empty());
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
        check_condition!(report.rejected.is_empty(), "{report:?}");
        check_assert_eq!(report.selected, (mode != Off).then_some(cut));
        check_assert_eq!(
            report.shadow_match,
            matches!(mode, Shadow { .. }).then_some(true)
        );
        check_condition!(world.runtime.shards[0].run_state_contains(RUN));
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
    check_condition!(rows > 512);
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
            check_assert_eq!(outcome, CheckpointTurn::Stored);
            break;
        }
        let slice = remaining.min(256);
        check_assert_eq!(outcome, CheckpointTurn::Replayed(slice));
        check_condition!(world.db.checkpoints(RUN)?.is_empty());
        remaining -= slice;
        worker_more_evidence(&mut world)?;
        tail += 1;
        check_assert_eq!(
            world.runtime.shards[0].journal_sequence_for(RUN).get(),
            rows + tail
        );
    }
    let stored = world.db.checkpoints(RUN)?;
    let [(key, bytes)] = stored.as_slice() else {
        return Err("expected one image".into());
    };
    check_assert_eq!(*key, cut);
    let expected = timed(world.clock, || world.runtime.image_of_rows(RUN, &prefix))?
        .ok_or("missing gate pause")?;
    check_assert_eq!(*bytes, expected.store()?);
    check_assert_eq!((worker.oversized(), worker.failures()), (0, 0));
    check_assert_eq!(worker.turn(&world.runtime), CheckpointTurn::Idle);
    worker_measure_restarts(world, cut)
}

fn round_robin_world(step_budget_per_tick: u64) -> Check<(World, CompiledWorkflow, [RunId; 3])> {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let plan = load(PLANS[0].1)?;
    let mut live = world(&plan, (Instant::now(), 1_000))?;
    let config = ShardConfig {
        policy: RuntimePolicy::Strict,
        step_budget_per_tick,
        ..runtime_config()
    };
    live.runtime = Runtime::new(
        NonZeroUsize::new(3).ok_or("shards")?,
        config,
        StorageRuntimeJournal::shared_strict(live.db.clone()),
    )?;
    let [first, peer, distant] = [3, 6, 5].map(RunId::new);
    let runs = [first, peer, distant];
    Ok((live, plan, runs))
}

include!("rolling_worker.rs");

#[test]
fn worker_round_robin_skips_a_deferred_run_and_empty_shard_then_wraps() -> Check {
    let (mut live, plan, runs) = round_robin_world(runtime_config().step_budget_per_tick)?;
    let [first, peer, distant] = runs;
    // Home 0 has two runs, home 1 is empty, home 2 has one. Freeze time
    // while they reach the timer, leaving all three eligible together.
    timed(live.clock, || -> Check {
        for run in runs {
            live.runtime
                .submit_direct_with_inputs_grants_and_contracts(
                    run,
                    plan.clone(),
                    Box::default(),
                    CapabilitySet::empty(),
                    contracts(&plan),
                )?;
        }
        for _ in 0..8 {
            live.runtime.tick_all()?;
        }
        Ok(())
    })?;
    for (run, index) in [(first, 0), (peer, 0), (distant, 2)] {
        check_condition!(live.runtime.shards[index].pending_timer_get(run).is_some());
    }
    let mut worker = CheckpointWorker::new(1, image::MAX_IMAGE_BYTES);
    // The first slot has an undrained row. It becomes eligible immediately
    // after the miss, but may not jump the queue ahead of the other runs.
    let cursor = live.runtime.shards[0].journal_sequence_for(first);
    live.runtime.shards[0]
        .seed_journal_sequence(first, vb_storage::EventSeq::new(cursor.get() + 1))?;
    check_assert_eq!(worker.turn(&live.runtime), CheckpointTurn::Idle);
    live.runtime.shards[0].seed_journal_sequence(first, cursor)?;
    let step = |worker: &mut CheckpointWorker| timed(live.clock, || worker.turn(&live.runtime));
    let mut stored = Vec::new();
    for run in [peer, distant, first] {
        if run == distant {
            check_assert_eq!(step(&mut worker), CheckpointTurn::Idle, "empty shard");
        }
        let rows = live.db.events_for_run_full(run)?;
        let count = u64::try_from(rows.len())?;
        check_assert_eq!(step(&mut worker), CheckpointTurn::Replayed(count));
        check_condition!(live.db.checkpoints(run)?.is_empty());
        check_assert_eq!(step(&mut worker), CheckpointTurn::Stored);
        stored.push(run);
        for id in runs {
            let images = live.db.checkpoints(id)?;
            check_assert_eq!(images.len(), usize::from(stored.contains(&id)), "{id:?}");
        }
        let image =
            timed(live.clock, || live.runtime.image_of_rows(run, &rows))?.ok_or("timer pause")?;
        check_assert_eq!(
            live.db.checkpoints(run)?,
            vec![(image.covers().last, image.store()?)]
        );
    }
    for _ in 0..4 {
        check_assert_eq!(step(&mut worker), CheckpointTurn::Idle);
    }
    check_assert_eq!((worker.oversized(), worker.failures()), (0, 0));
    Ok(())
}
