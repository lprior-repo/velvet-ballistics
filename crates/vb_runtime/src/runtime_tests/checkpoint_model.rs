// TLC projects an interrupted write to cut|previous|pending|retained|selected.
// Abstract row counts are order labels, not journal offsets. Embed each distinct
// boundary at a distinct real pause, preserving equality and nonempty tails.
struct CrashPath<'a> {
    cut: &'a str,
    old: usize,
    pending: usize,
    end: usize,
    selected: usize,
}

fn crash_path<'a>(line: &'a str, pauses: &[usize]) -> Check<CrashPath<'a>> {
    let fields: Vec<_> = line.split('|').collect();
    let [cut, old, pending, end, selected] = fields.as_slice() else {
        return Err("invalid checkpoint trace".into());
    };
    let offset = |field: &str| -> Check<usize> {
        match field.parse::<usize>()? {
            0 => Ok(0),
            n @ 2..=6 => Ok(pauses[n - 2]),
            _ => Err("unknown checkpoint label".into()),
        }
    };
    Ok(CrashPath {
        cut,
        old: offset(old)?,
        pending: offset(pending)?,
        end: offset(end)?,
        selected: offset(selected)?,
    })
}

fn crash_write(world: &World, head: &[J], cut: &str) -> Check {
    let image = timed(world.clock, || world.runtime.image_of_rows(RUN, head))?
        .ok_or("not a checkpoint pause")?;
    let mut bytes = image.store()?;
    match cut {
        "Lost" => return Ok(()),
        "Whole" => (),
        "Torn" => bytes.truncate(bytes.len() / 2),
        _ => return Err("unknown crash cut".into()),
    }
    world.db.put_checkpoint(RUN, image.covers().last, &bytes)?;
    Ok(())
}

// Test adapter until startup owns selection. Only a decode refusal may be
// skipped in these paths. An unexpected image replay error fails the test.
fn crash_read(world: &World, rows: &[J]) -> Check<(usize, Outcome)> {
    let runtime = &world.runtime;
    for (key, bytes) in world.db.checkpoints(RUN)?.into_iter().rev() {
        let Ok(image) = RunImage::load(&bytes) else {
            continue;
        };
        assert_eq!(image.covers().last, key);
        let n = usize::try_from(key.get())? + 1;
        let (head, tail) = rows.split_at(n);
        let digest = RunImage::rows_digest(head)?;
        let product = runtime.recover_product_from_image(RUN, image, head, digest, tail)?;
        return Ok((n, outcome(Ok(product))));
    }
    Ok((0, outcome(runtime.recover_product(RUN))))
}

fn reopen_checkpoint(world: World) -> Check<World> {
    let World {
        _dir,
        db,
        runtime,
        clock,
    } = world;
    drop(runtime);
    drop(db);
    let db = Arc::new(FjallJournal::open(_dir.path(), None)?);
    let journal = StorageRuntimeJournal::shared_strict(db.clone());
    let config = ShardConfig {
        policy: RuntimePolicy::Strict,
        step_budget_per_tick: 1,
        ..runtime_config()
    };
    let runtime = Runtime::new(NonZeroUsize::MIN, config, journal)?;
    Ok(World {
        _dir,
        db,
        runtime,
        clock,
    })
}

fn replay_crash(path: CrashPath<'_>, plan: &CompiledWorkflow, source: &Story) -> Check {
    let rows = &source.rows[..path.end];
    let inputs = source.world.db.run_inputs(RUN)?.ok_or("run inputs")?;
    let world = restarted(plan, rows, &inputs, source.world.clock)?;
    if path.old != 0 {
        crash_write(&world, &rows[..path.old], "Whole")?;
    }
    crash_write(&world, &rows[..path.pending], path.cut)?;
    let world = reopen_checkpoint(world)?;
    assert_eq!(world.db.events_for_run_full(RUN)?, rows);
    let count = usize::from(path.old != 0) + usize::from(path.cut != "Lost");
    assert_eq!(world.db.checkpoints(RUN)?.len(), count);
    let (selected, actual) = source.at(|| crash_read(&world, rows))?;
    assert_eq!(selected, path.selected, "{}", path.cut);
    let expected = source.from_all_rows(rows);
    assert!(matches!(expected, Ok(Ok(_))), "expected resumable pause");
    same(&with_values(actual, &source.known), &expected, path.cut);
    Ok(())
}

#[test]
fn checkpoint_crash_paths_match_tlc() -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let case = CASES[9]; // together: multiple kinds of pause in one run
    let plan = load(case.hex)?;
    let mut source = story(case)?;
    source.pauses.dedup();
    assert!(source.pauses.len() >= 5);
    let paths = include_str!("../../../../tests/fixtures/checkpoint/crash.rows");
    let distinct: BTreeSet<_> = paths.lines().collect();
    assert_eq!(distinct.len(), 75);
    for cut in ["Lost", "Whole", "Torn"] {
        assert_eq!(
            distinct.iter().filter(|row| row.starts_with(cut)).count(),
            25
        );
    }
    for line in distinct {
        replay_crash(crash_path(line, &source.pauses)?, &plan, &source)?;
    }
    Ok(())
}
