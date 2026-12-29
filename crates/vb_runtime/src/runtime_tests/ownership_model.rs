use std::collections::{BTreeMap, BTreeSet, VecDeque};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn apply(runtime: &mut Runtime, op: &str) -> Check {
    let [kind, digit @ b'0'..=b'9'] = *op.as_bytes() else {
        return Err(op.to_owned().into());
    };
    let id = u32::from(digit - b'0');
    match kind {
        b'A' => submit_suspended(
            runtime,
            RunId::new(u64::from(id)),
            suspended_workflow().ok_or("workflow")?,
        )?,
        b'X' => check_condition!(runtime.tick_shard(id, ShardDirective::Continue)?),
        b'M' | b'R' if id <= 1 => {
            let active = runtime.shard_status(id)?.active_runs;
            let result = runtime.tick_shard(id, ShardDirective::Migrate { target: 1 - id });
            if kind == b'R' {
                check_assert_eq!(result, Err(RuntimeError::QueueFull));
            } else {
                check_assert_eq!(result?, active > 0);
            }
        }
        _ => return Err(op.to_owned().into()),
    }
    Ok(())
}

fn abort_staged(runtime: &mut Runtime, before: &str, op: &str) -> Check {
    let [cut, digit @ b'0'..=b'1'] = *op.as_bytes() else {
        return Err(op.into());
    };
    let source = usize::from(digit - b'0');
    let charge = runtime.global_cost_usage();
    let shard = runtime.shards.get_mut(source).ok_or(op.to_owned())?;
    if cut == b'B' {
        shard.command_queue.stage_migration_source()?;
        check_condition!(shard.command_queue.is_migration_fenced());
        shard.command_queue.restore_migration_source()?;
    } else {
        let head = before
            .split(':')
            .nth(source)
            .and_then(|q| q.chars().next())
            .and_then(|c| c.to_digit(10))
            .ok_or(before.to_owned())?;
        let run = RunId::new(u64::from(head));
        shard.checked_out_run_insert(run)?;
        let id = u32::try_from(source)?;
        check_assert_eq!(
            runtime.tick_shard(id, ShardDirective::Migrate { target: 1 - id }),
            Err(RuntimeError::UnsupportedOperation {
                operation: "migrate_source_run_owned"
            })
        );
        let shard = runtime.shards.get_mut(source).ok_or(op.to_owned())?;
        check_condition!(shard.checked_out_run_contains(run));
        shard.checked_out_run_remove(run);
    }
    for shard in &runtime.shards {
        check_condition!(!shard.command_queue.is_migration_fenced());
    }
    check_assert_eq!(runtime.global_cost_usage(), charge);
    Ok(())
}

fn consume(runtime: &Runtime) -> Check<String> {
    let mut state = String::new();
    for shard in &runtime.shards {
        let count = shard.command_queue_len();
        if count == 0 {
            state.push('-');
        }
        for _ in 0..count {
            let command = shard
                .command_queue
                .pop()
                .ok_or("missing queued submission")?;
            let crate::shard::ShardCommand::SubmitWithInputsAndContracts { run, .. } = command
            else {
                return Err(format!("unexpected command {command:?}").into());
            };
            state.push_str(&run.get().to_string());
            check_assert_eq!(shard.command_queue_pending_for(run), 0);
        }
        state.push(':');
    }
    for id in [1, 2, 4] {
        let run = RunId::new(id);
        let mut owner = '-';
        for (shard, code) in runtime.shards.iter().zip(['0', '1']) {
            if shard.run_state_contains(run) {
                check_assert_eq!(owner, '-');
                check_condition!(shard.pending_action_get(run).is_some());
                owner = code;
            }
        }
        state.push(owner);
    }
    Ok(state)
}

#[test]
fn ownership_model_replays_tlc_transfers() -> Check {
    replay_ownership(OWNERSHIP)
}

const EXPECTED_ROWS: usize = 553;
const OWNERSHIP: &str = include_str!("../../tests/fixtures/shard_ownership.txt");

#[test]
fn ownership_model_rejects_missing_self_loop() -> Check {
    let row = OWNERSHIP
        .lines()
        .find(|row| row.contains("|B1|"))
        .ok_or("missing abort")?;
    let missing = OWNERSHIP.replacen(&format!("{row}\n"), "", 1);
    let error = replay_ownership(&missing)
        .err()
        .ok_or("accepted missing abort")?;
    check_assert_eq!(error.to_string(), "ownership rows: expected 553, got 552");
    Ok(())
}

#[test]
fn ownership_model_rejects_duplicate_edge() -> Check {
    let mut rows = OWNERSHIP.lines();
    let first = rows.next().ok_or("first edge")?;
    let second = rows.next().ok_or("second edge")?;
    let duplicate = OWNERSHIP.replacen(second, first, 1);
    let error = replay_ownership(&duplicate)
        .err()
        .ok_or("accepted duplicate edge")?;
    check_assert_eq!(
        error.to_string(),
        format!("duplicate ownership edge: {first}")
    );
    Ok(())
}

fn replay_ownership(fixture: &str) -> Check {
    let expected_rows = fixture.lines().count();
    if expected_rows != EXPECTED_ROWS {
        return Err(
            format!("ownership rows: expected {EXPECTED_ROWS}, got {expected_rows}").into(),
        );
    }
    let mut processed_rows = 0;
    let mut edges = BTreeMap::new();
    for row in fixture.lines() {
        let (before, rest) = row.split_once('|').ok_or(row)?;
        let (op, after) = rest.split_once('|').ok_or(row)?;
        if edges
            .entry(before)
            .or_insert_with(BTreeMap::new)
            .insert(op, after)
            .is_some()
        {
            return Err(format!("duplicate ownership edge: {row}").into());
        }
    }
    let initial = "-:-:---";
    let mut work = VecDeque::from([(initial, Vec::new())]);
    let mut seen = BTreeSet::from([initial]);
    let mut kinds = BTreeSet::new();
    while let Some((before, path)) = work.pop_front() {
        for (op, after) in edges.remove(before).unwrap_or_default() {
            let mut runtime = Runtime::new_for_tests_and_benchmarks_only(
                NonZeroUsize::new(2).ok_or("shards")?,
                ShardConfig {
                    command_queue_capacity: 2,
                    ..runtime_config()
                },
            )?;
            for &prefix in &path {
                apply(&mut runtime, prefix)?;
            }
            if op.starts_with(['B', 'P']) {
                check_assert_eq!(before, after);
                abort_staged(&mut runtime, before, op)?;
            } else {
                apply(&mut runtime, op)?;
            }
            check_assert_eq!(consume(&runtime)?, after, "{path:?} {before} {op}");
            processed_rows += 1;
            kinds.insert(op.as_bytes()[0]);
            if seen.insert(after) {
                let mut next = path.clone();
                next.push(op);
                work.push_back((after, next));
            }
        }
    }
    check_condition!(edges.is_empty());
    check_assert_eq!(processed_rows, expected_rows, "ownership fixture row loss");
    check_assert_eq!(kinds, BTreeSet::from(*b"ABMPRX"));
    Ok(())
}
