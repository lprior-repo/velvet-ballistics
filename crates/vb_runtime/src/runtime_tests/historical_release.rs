// The checkpoint and inputs are genuine. Only the artifact available at restart
// is wrong: a fresh submission of the same plan under today's verifier.
#[test]
fn current_artifact_cannot_resume_a_historical_pause_until_exact_bytes_return() -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let live = story(find("serial_loop")?)?;
    let plan = &live.known.recovered.workflow;
    let current = live
        .world
        .db
        .run_inputs(RUN)?
        .ok_or("missing current inputs")?;
    let retained: vb_storage::CompiledIrRecord = postcard::from_bytes(include_bytes!(
        "../../tests/fixtures/checkpoint/older_serial_loop.postcard"
    ))?;
    let (_, text) = OLDER
        .iter()
        .find(|(name, _)| *name == "serial_loop")
        .ok_or("old journal")?;
    let history = text.lines().map(row_of).collect::<Check<Vec<_>>>()?;
    let cut = *live.pauses.first().ok_or("missing first pause")?;
    let rows = history.get(..cut).ok_or("short historical journal")?;
    let Some(J::RunAdmissionBudget {
        artifact_digest, ..
    }) = rows.get(1)
    else {
        return Err("missing old admission".into());
    };
    check_assert_eq!(*artifact_digest, retained.digest);
    check_assert_ne!(*artifact_digest, current.artifact_digest());
    let inputs = RunInputsRecord::new(
        RUN,
        retained.digest,
        current.source_digest(),
        plan,
        current.inputs().into(),
    )?;
    let clock = live.world.clock;
    let writer = restarted(plan, rows, &inputs, clock)?;
    writer.db.put_compiled_ir(&retained)?;
    let image = timed(clock, || writer.runtime.image_of_rows(RUN, rows))?
        .ok_or("missing historical image")?;
    let key = image.covers().last;
    let saved = restarted(plan, rows, &inputs, clock)?;
    saved.db.put_checkpoint(RUN, key, &image.store()?)?;
    saved.db.persist_strict()?;
    let mut fresh = reopen_checkpoint(saved)?;
    check_condition!(fresh.db.compiled_ir(current.artifact_digest())?.is_some());
    check_condition!(fresh.db.compiled_ir(retained.digest)?.is_none());
    let mode = CheckpointStartup::On {
        max_bytes: image::MAX_IMAGE_BYTES,
    };
    let mut report = CheckpointReport::default();
    timed(clock, || -> Check {
        let result = fresh
            .runtime
            .recover_stored_run_with_checkpoint(RUN, mode, &mut report);
        check_condition!(
            matches!(&result, Err(crate::RuntimeError::RecoveryCannotResume { reason }) if reason == "artifact_missing"),
            "{result:?}"
        );
        check_assert_eq!(
            report,
            CheckpointReport {
                rejected: vec![CheckpointRejection::Replay],
                ..Default::default()
            }
        );
        let shard = fresh.runtime.shards.first().ok_or("no shard")?;
        check_condition!(!shard.knows_run(RUN));
        check_condition!(shard.run_state_get(RUN).is_none());
        check_assert_eq!(fresh.db.events_for_run_full(RUN)?, rows);

        // Retry on the same runtime, changing neither the journal nor the image.
        fresh.db.put_compiled_ir(&retained)?;
        fresh
            .runtime
            .recover_stored_run_with_checkpoint(RUN, mode, &mut report)?;
        check_assert_eq!(
            report,
            CheckpointReport {
                selected: Some(key),
                ..Default::default()
            }
        );
        let mut full = writer;
        full.runtime.recover_stored_run(RUN)?;
        check_assert_eq!(parts(&fresh), parts(&full));
        check_assert_eq!(
            fresh.db.events_for_run_full(RUN)?,
            full.db.events_for_run_full(RUN)?
        );
        Ok(())
    })
}
