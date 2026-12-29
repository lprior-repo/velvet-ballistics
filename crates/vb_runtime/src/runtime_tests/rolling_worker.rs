// Three continuously eligible runs. Append a real gate decision between the
// read and the write so the next round is due before this one even finishes.
fn rolling_grow(live: &mut World, run: RunId) -> Check {
    live.clock.0 += Duration::from_millis(1);
    live.clock.1 += 1;
    timed(live.clock, || -> Check {
        decide_run(
            live,
            run.get(),
            gate::GateDecision::RequestMoreEvidence,
            "approves",
            run,
        )?;
        live.runtime.tick_all()?;
        Ok(())
    })
}

fn rolling_world() -> Check<(World, [RunId; 3])> {
    let (mut live, plan, runs) = round_robin_world(1)?;
    // Admit each run and pause it before its timer becomes pending.
    for (run, home) in runs.into_iter().zip([0, 0, 2]) {
        timed(live.clock, || -> Check {
            live.runtime
                .submit_direct_with_inputs_grants_and_contracts(
                    run,
                    plan.clone(),
                    Box::default(),
                    CapabilitySet::empty(),
                    contracts(&plan),
                )?;
            live.runtime.tick_all()?;
            open_run_gate(&live, run.get(), run, home)?;
            live.runtime.tick_all()?;
            Ok(())
        })?;
    }
    // Distinct lengths make selection visible even before publication.
    for (i, run) in runs.into_iter().enumerate() {
        for _ in 0..i {
            rolling_grow(&mut live, run)?;
        }
    }
    Ok((live, runs))
}

fn rolling_images(live: &World, run: RunId, base: usize, saved: usize) -> Check {
    let rows = live.db.events_for_run_full(run)?;
    let mut expected = Vec::new();
    for offset in saved.saturating_sub(2)..saved {
        let prefix = rows.get(..base + offset).ok_or("missing frozen target")?;
        let image =
            timed(live.clock, || live.runtime.image_of_rows(run, prefix))?.ok_or("gate pause")?;
        expected.push((image.covers().last, image.store()?));
    }
    assert_eq!(
        live.db.checkpoints(run)?,
        expected,
        "run {run:?} saved {saved}"
    );
    Ok(())
}

fn rolling_turn(
    live: &mut World,
    worker: &mut CheckpointWorker,
    runs: [RunId; 3],
    action: &str,
    slot: usize,
) -> Check {
    let outcome = timed(live.clock, || worker.turn(&live.runtime));
    match action {
        "Read" => {
            let run = *runs
                .get(slot.checked_sub(1).ok_or("zero read")?)
                .ok_or("slot")?;
            let size = live.db.events_for_run_full(run)?.len();
            assert_eq!(outcome, CheckpointTurn::Replayed(u64::try_from(size)?));
            rolling_grow(live, run)?;
            assert_eq!(live.db.events_for_run_full(run)?.len(), size + 1);
        }
        "Store" if (1..=3).contains(&slot) => assert_eq!(outcome, CheckpointTurn::Stored),
        "Idle" if slot == 0 => assert_eq!(outcome, CheckpointTurn::Idle),
        _ => return Err("unknown worker action".into()),
    }
    Ok(())
}

#[test]
fn worker_round_robin_replays_rolling_turns() -> Check {
    let (mut live, runs) = rolling_world()?;
    let mut worker = CheckpointWorker::new(1, image::MAX_IMAGE_BYTES);
    let mut base = [0; 3];
    for (size, run) in base.iter_mut().zip(runs) {
        *size = live.db.events_for_run_full(run)?.len();
    }
    let mut turns = 0;
    for row in include_str!("rolling_worker.rows").lines() {
        let fields = row.split('|').collect::<Vec<_>>();
        let [turn, action, slot, a, b, c] = fields.as_slice() else {
            return Err("rolling row".into());
        };
        turns += 1;
        assert_eq!(turn.parse::<usize>()?, turns);
        rolling_turn(&mut live, &mut worker, runs, action, slot.parse()?)?;
        for ((run, size), saved) in runs.into_iter().zip(base).zip([a, b, c]) {
            rolling_images(&live, run, size, saved.parse()?)?;
        }
    }
    assert_eq!(turns, 21);
    assert_eq!((worker.oversized(), worker.failures()), (0, 0));
    Ok(())
}
