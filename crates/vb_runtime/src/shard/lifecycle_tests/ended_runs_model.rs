// `specs/tla/EndedRuns.tla`, path by path, on a shard that holds two runs.
use super::*;
use crate::runtime::tlc_paths::{Check, replay};
use crate::shard::CancelRequest;

fn begin() -> Check<Shard> {
    let config = ShardConfig {
        max_active_runs: 2,
        ..small_config()
    };
    Ok(Shard::new(config)?)
}

fn step(mut shard: Shard, op: &str) -> Check<(Shard, String)> {
    let (op, run) = op.split_at(op.len() - 1);
    let run = RunId::new(run.parse()?);
    match op {
        "start" => submit_run(
            &mut shard,
            run,
            require_workflow("wait", wait_workflow())?,
            &[],
        ),
        "kill" => shard.handle_kill(run, None)?,
        other => return Err(format!("unknown op {other}").into()),
    }
    let seen = (1..=4)
        .map(RunId::new)
        .map(|run| -> Check<char> {
            let live = shard.run_state_contains(run);
            check_assert_eq!(shard.runtime_state_get(run).is_some(), live);
            check_assert_eq!(shard.pending_timer_get(run).is_some(), live);
            check_condition!(!shard.checked_out_run_contains(run));
            Ok(match shard.cancel_request(run) {
                CancelRequest::Queue => 'L',
                CancelRequest::AlreadyOver => 'O',
                CancelRequest::Unknown => 'U',
            })
        })
        .collect::<Check<String>>()?;
    Ok((shard, seen))
}

#[test]
fn ended_runs_replay_every_tlc_path() -> Check {
    let rows = include_str!("../../../tests/fixtures/ended_runs.txt");
    check_assert_eq!(replay(rows, begin, step)?, 731);
    Ok(())
}
