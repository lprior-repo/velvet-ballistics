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
        b'X' => assert!(runtime.tick_shard(id, ShardDirective::Continue)?),
        b'M' | b'R' if id <= 1 => {
            let active = runtime.shard_status(id)?.active_runs;
            let result = runtime.tick_shard(id, ShardDirective::Migrate { target: 1 - id });
            if kind == b'R' {
                assert_eq!(result, Err(RuntimeError::QueueFull));
            } else {
                assert_eq!(result?, active > 0);
            }
        }
        _ => return Err(op.to_owned().into()),
    }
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
            assert_eq!(shard.command_queue_pending_for(run), 0);
        }
        state.push(':');
    }
    for id in [1, 2, 4] {
        let run = RunId::new(id);
        let mut owner = '-';
        for (shard, code) in runtime.shards.iter().zip(['0', '1']) {
            if shard.run_state_contains(run) {
                assert_eq!(owner, '-');
                assert!(shard.pending_action_get(run).is_some());
                owner = code;
            }
        }
        state.push(owner);
    }
    Ok(state)
}

#[test]
fn ownership_model_replays_tlc_transfers() -> Check {
    let mut edges = BTreeMap::new();
    for row in include_str!("../../tests/fixtures/shard_ownership.txt").lines() {
        let (before, rest) = row.split_once('|').ok_or(row)?;
        let (op, after) = rest.split_once('|').ok_or(row)?;
        assert!(
            edges
                .entry(before)
                .or_insert_with(BTreeMap::new)
                .insert(op, after)
                .is_none()
        );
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
            apply(&mut runtime, op)?;
            assert_eq!(consume(&runtime)?, after, "{path:?} {before} {op}");
            kinds.insert(op.as_bytes()[0]);
            if seen.insert(after) {
                let mut next = path.clone();
                next.push(op);
                work.push_back((after, next));
            }
        }
    }
    assert!(edges.is_empty());
    assert_eq!(kinds, BTreeSet::from(*b"AMRX"));
    Ok(())
}
