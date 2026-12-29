// A server that starts from the image of the pause before the last and from the rows behind
// it does what a server does that replays every row: the same state after every tick, and
// the same rows to the end.

fn servers_agree(case: Case) -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let plan = load(case.hex)?;
    let (live, points) = uninterrupted(&plan, case.failures)?;
    let all = live.db.events_for_run_full(RUN)?;
    let inputs = live.db.run_inputs(RUN)?.ok_or("run inputs")?;
    for pair in points[..points.len() - 1].windows(2) {
        let [stored, here] = pair else { continue };
        let (covered, rows) = (&all[..stored.rows], &all[..here.rows]);
        let mut full = restarted(&plan, rows, &inputs, here.clock)?;
        recover(&mut full, None)?;
        let mut kept = restarted(&plan, rows, &inputs, here.clock)?;
        let image = timed(kept.clock, || kept.runtime.image_of_rows(RUN, covered))?;
        let bytes = image.ok_or("no image at a pause")?.store()?;
        timed(kept.clock, || -> Check {
            let image = RunImage::load(&bytes)?;
            let journal_head = &rows[..stored.rows];
        let covered_digest = RunImage::rows_digest(journal_head)?;
        let behind = &rows[stored.rows..];
        let product = kept
                .runtime
                .recover_product_from_image(RUN, image, journal_head, covered_digest, behind)?;
            let RuntimeRecoveryProduct::Resumable(product) = product else {
                return Err("not resumable".into());
            };
            let policy = PolicyAuthority::Runtime;
            let command = kept.runtime.recover_command(*product, policy)?;
            Ok(kept.runtime.shards[0].handle_recover(command)?)
        })?;
        while kept.runtime.shards[0].run_state_get(RUN).is_some() {
            let apart = differing(&parts(&kept), &parts(&full));
            check_condition!(apart.is_empty(), "behind {} rows: {apart:?}", here.rows);
            turn(&mut full, &plan, case.failures)?;
            turn(&mut kept, &plan, case.failures)?;
        }
        for server in [&full, &kept] {
            check_condition!(server.db.events_for_run_full(RUN)? == all, "other rows");
        }
    }
    Ok(())
}

#[test]
fn a_server_that_starts_from_an_image_agrees_with_one_that_replays_every_row() -> Check {
    std::thread::scope(|scope| {
        let plain = CASES
            .into_iter()
            .filter(|case| case.script == Script::Plain);
        let servers: Vec<_> = plain
            .map(|case| {
                let agree = move || servers_agree(case).map_err(|error| error.to_string());
                (case.name, scope.spawn(agree))
            })
            .collect();
        for (name, agreed) in servers {
            let agreed = agreed.join().map_err(|_| format!("{name}: see above"))?;
            agreed.map_err(|error| format!("{name}: {error}"))?;
        }
        Ok(())
    })
}

// The constructor rejects Together inside Together. At a real admitted pause,
// both lanes of this group are active when the nested action fails.
#[test]
fn stored_branch_failure_releases_both_lanes_before_handler_pause() -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let case = Case {
        name: "branch_failure",
        hex: include_str!("../../tests/fixtures/checkpoint/branch_failure.hex"),
        failures: 1,
        script: Script::Plain,
    };
    let history = story(case)?;
    let failed = history.rows.iter().position(|row| matches!(row, J::ActionFailedEvent { .. }))
        .ok_or("handler never received a failed action")?;
    let before = history.pauses.iter().copied().rfind(|cut| *cut <= failed).ok_or("no active pause")?;
    let after = history.pauses.iter().copied().find(|cut| *cut > failed).ok_or("no handler pause")?;
    let mut fold = RecoveryFold::new(&history.known);
    for row in &history.rows[..before] { fold.push(row); }
    let bytes = fold.image().ok_or("no image with active lanes")?.store()?;
    let mut restarted = RecoveryFold::from_image(&history.known, RunImage::load(&bytes)?)?;
    check_assert_eq!(history.says(&restarted)??.frame.parallel_in_flight(), 2);
    for row in &history.rows[before..after] { restarted.push(row); }
    let resumed = history.says(&restarted);
    same(&resumed, &history.replay_all_rows(&history.rows[..after]), "handler pause");
    check_assert_eq!(resumed??.frame.parallel_in_flight(), 0);
    servers_agree(case)
}
