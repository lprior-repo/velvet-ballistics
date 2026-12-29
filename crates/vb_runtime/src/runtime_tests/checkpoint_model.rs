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
            n @ 2..=6 => n
                .checked_sub(2)
                .and_then(|index| pauses.get(index))
                .copied()
                .ok_or_else(|| "missing checkpoint pause".into()),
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
        "Torn" => bytes.truncate(bytes.len().checked_div(2).ok_or("invalid cut")?),
        _ => return Err("unknown crash cut".into()),
    }
    world.db.put_checkpoint(RUN, image.covers().last, &bytes)?;
    Ok(())
}

use crate::runtime::{CheckpointRejection, CheckpointReport, CheckpointStartup};

fn check_startup_report(
    path: &CrashPath<'_>,
    mode: CheckpointStartup,
    report: CheckpointReport,
) -> Check {
    if mode == CheckpointStartup::Off {
        check_assert_eq!(report, CheckpointReport::default());
        return Ok(());
    }
    let selected = path
        .selected
        .checked_sub(1)
        .map(u64::try_from)
        .transpose()?
        .map(vb_storage::EventSeq::new);
    let rejected = match (path.cut, path.old) {
        ("Torn", _) => vec![CheckpointRejection::Image(ImageRefusal::Length)],
        ("Lost", 0) => vec![CheckpointRejection::Missing],
        _ => vec![],
    };
    let shadow = matches!(mode, CheckpointStartup::Shadow { .. });
    check_assert_eq!(report.selected, selected, "{mode:?} {}", path.cut);
    check_assert_eq!(report.rejected, rejected);
    check_assert_eq!(
        report.shadow_match,
        (shadow && selected.is_some()).then_some(true)
    );
    Ok(())
}

fn check_startup_modes(
    world: &World,
    source: &Story,
    path: &CrashPath<'_>,
    expected: &RuntimeRecoveryProduct,
) -> Check {
    use CheckpointStartup::{Off, On, Shadow};
    let max_bytes = usize::try_from(vb_storage::constants::MAX_CHECKPOINT_BYTES)?;
    for mode in [Off, Shadow { max_bytes }, On { max_bytes }] {
        let mut report = CheckpointReport::default();
        let product = source.at(|| {
            world
                .runtime
                .recover_stored_product_with_checkpoint(RUN, mode, &mut report)
        })?;
        check_startup_report(path, mode, report)?;
        same(&product, expected, &format!("{mode:?} {}", path.cut));
    }
    Ok(())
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

fn full_reference(source: &Story, rows: &[J]) -> Check<RuntimeRecoveryProduct> {
    let product = source.at(|| {
        source.world.runtime.recover_product_from(
            RUN,
            rows.to_vec(),
            source.world.db.clone(),
            PolicyAuthority::Admission,
        )
    })?;
    check_condition!(
        matches!(product, RuntimeRecoveryProduct::Resumable(_)),
        "expected resumable pause"
    );
    Ok(product)
}

fn replay_crash(path: CrashPath<'_>, plan: &CompiledWorkflow, source: &Story) -> Check {
    let rows = source.rows.get(..path.end).ok_or("invalid journal cut")?;
    let inputs = source.world.db.run_inputs(RUN)?.ok_or("run inputs")?;
    let world = restarted(plan, rows, &inputs, source.world.clock)?;
    if path.old != 0 {
        crash_write(
            &world,
            rows.get(..path.old).ok_or("invalid old pause")?,
            "Whole",
        )?;
    }
    crash_write(
        &world,
        rows.get(..path.pending).ok_or("invalid pending pause")?,
        path.cut,
    )?;
    let world = reopen_checkpoint(world)?;
    check_assert_eq!(world.db.events_for_run_full(RUN)?, rows);
    let count = [path.old != 0, path.cut != "Lost"]
        .into_iter()
        .filter(|present| *present)
        .count();
    check_assert_eq!(world.db.checkpoints(RUN)?.len(), count);
    let expected = full_reference(source, rows)?;
    check_startup_modes(&world, source, &path, &expected)
}

#[test]
fn checkpoint_crash_paths_match_tlc() -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let case = CASES
        .into_iter()
        .find(|case| case.name == "together")
        .ok_or("missing together plan")?;
    let plan = load(case.hex)?;
    let mut source = story(case)?;
    source.pauses.dedup();
    check_condition!(source.pauses.len() >= 5);
    let paths = include_str!("../../tests/fixtures/checkpoint/crash.rows");
    let distinct: BTreeSet<_> = paths.lines().collect();
    check_assert_eq!(distinct.len(), 75);
    for cut in ["Lost", "Whole", "Torn"] {
        check_assert_eq!(
            distinct.iter().filter(|row| row.starts_with(cut)).count(),
            25
        );
    }
    for line in distinct {
        replay_crash(crash_path(line, &source.pauses)?, &plan, &source)?;
    }
    Ok(())
}
