use crate::runtime::tlc_paths::{Check, replay};
use std::time::{Duration, Instant};

const GENERATION_RUNS: [RunId; 3] = [RunId::new(1), RunId::new(2), RunId::new(3)];

struct ArmedShard {
    shard: Shard,
    other: RunId,
    deadline: Instant,
    spent: Vec<(RunId, u64)>,
}

fn activate(shard: &mut Shard, run: RunId) -> Check {
    let workflow = two_action_workflow().ok_or("workflow")?;
    submit_run(shard, run, workflow, &[(SlotIdx::ZERO, SlotValue::I64(1))]);
    if shard.run_state_contains(run) && shard.pending_timer_get(run).is_none() {
        return Ok(());
    }
    Err(format!("{run:?} is not live").into())
}

fn two_live_runs() -> Check<ArmedShard> {
    let mut shard = Shard::new(ShardConfig {
        max_active_runs: 2,
        ..small_config()
    })?;
    let [first, other, _] = GENERATION_RUNS;
    activate(&mut shard, first)?;
    activate(&mut shard, other)?;
    Ok(ArmedShard {
        shard,
        other,
        deadline: Instant::now() + Duration::from_secs(1),
        spent: Vec::new(),
    })
}

/// Arms the next generation the way a drive does, or one that the caller picks.
fn arm(state: &mut ArmedShard, run: RunId, picked: bool) -> Check<&'static str> {
    let shard = &mut state.shard;
    let next = shard.scheduled_timer_generation(run, 0)?;
    let timer = PendingTimer {
        step: StepIdx::ZERO,
        kind: PendingTimerKind::Wait,
        generation: if picked { next + 1 } else { next },
        deadline: state.deadline,
    };
    let armed = if picked {
        shard.pending_timer_insert(run, timer)
    } else {
        shard.prepare_pending_timer(run, timer)?;
        shard.install_scheduled_timer(run, timer)
    };
    match armed {
        Ok(_) => {
            state.spent.push((run, timer.generation));
            Ok("Ok")
        }
        Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 2 }) => Ok("Refused"),
        Err(error) => Err(error.into()),
    }
}

fn swap(state: &mut ArmedShard) -> Check<&'static str> {
    let old = state.other;
    let [_, second, third] = GENERATION_RUNS;
    state.other = if old == second { third } else { second };
    state.shard.handle_cancel(old, None)?;
    activate(&mut state.shard, state.other)?;
    Ok("Ok")
}

fn observe(state: &ArmedShard, reply: &str) -> Check<String> {
    let mut armed = String::new();
    let mut next = String::new();
    for run in GENERATION_RUNS {
        let timer = state.shard.pending_timer_get(run);
        for (owner, generation) in &state.spent {
            let accepts = timer.is_some_and(|timer| {
                *owner == run
                    && timer.matches_authority(*generation, state.deadline, PendingTimerKind::Wait)
            });
            let latest = state.spent.iter().rev().find(|(owner, _)| *owner == run);
            check_condition!(!accepts || latest == Some(&(run, *generation)));
        }
        armed.push_str(&timer.map_or(0, |timer| timer.generation).to_string());
        let after = state.shard.next_pending_timer_generation(run);
        next.push_str(&after.ok_or("no generation left")?.to_string());
    }
    Ok(format!("{reply}|{armed}|{next}"))
}

#[test]
fn timer_generations_replay_every_tlc_edge() -> Check {
    let rows = include_str!("../../../tests/fixtures/timer_generations.txt");
    let walked = replay(rows, two_live_runs, |mut state, op| {
        let name = op.trim_end_matches(char::is_numeric);
        let run = match op.strip_prefix(name) {
            Some("") | None => state.other,
            Some(number) => RunId::new(number.parse()?),
        };
        let reply = match name {
            "arm" => arm(&mut state, run, false)?,
            "jump" => arm(&mut state, run, true)?,
            "drop" => {
                state.shard.pending_timer_remove(run).ok_or("no timer")?;
                "Ok"
            }
            "clear" => {
                state.shard.clear_pending_timers();
                "Ok"
            }
            "swap" => swap(&mut state)?,
            other => return Err(other.to_owned().into()),
        };
        let seen = observe(&state, reply)?;
        Ok((state, seen))
    })?;
    check_assert_eq!(walked, 5_285);
    Ok(())
}
