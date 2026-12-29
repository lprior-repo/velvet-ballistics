use super::Runtime;
use crate::RuntimeError;
use crate::shard::{InspectResponse, RunId, Shard, ShardCommand, ShardConfig};
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroUsize;

type Case<T = ()> = Result<T, Box<dyn std::error::Error>>;
const ROWS: &str = include_str!("../../tests/fixtures/shard_scheduler.txt");
const CAPACITY: usize = 2;
const ACCEPT_LIMIT: u8 = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct State {
    queues: [u8; 2],
    stopped: [bool; 2],
    accepted: u8,
    processed: u8,
    draining: bool,
}

fn commands(code: u8) -> impl Iterator<Item = u8> {
    std::iter::successors(Some(code), |q| Some(q / 4))
        .take_while(|q| *q != 0)
        .map(|q| q % 4)
}

fn parse(s: &str) -> Case<State> {
    let mut fields = s.split(',');
    let mut number = || -> Case<u8> { Ok(fields.next().ok_or("short state")?.parse()?) };
    let flag = |n| match n {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err("bad bit"),
    };
    let state = State {
        queues: [number()?, number()?],
        stopped: [flag(number()?)?, flag(number()?)?],
        accepted: number()?,
        processed: number()?,
        draining: flag(number()?)?,
    };
    check_condition!(fields.next().is_none());
    check_condition!(state.accepted <= ACCEPT_LIMIT);
    let mut total = usize::from(state.processed);
    for (q, stopped) in state.queues.into_iter().zip(state.stopped) {
        check_condition!(commands(q).all(|c| (1..=3).contains(&c)));
        let count = commands(q).count();
        check_condition!(count + usize::from(stopped) <= CAPACITY);
        total += count;
    }
    check_assert_eq!(total, usize::from(state.accepted));
    Ok(state)
}

fn run(shard: usize, code: u8) -> RunId {
    RunId::new(2 * u64::from(code) + u64::from(shard != 0))
}

fn command(shard: usize, code: u8) -> ShardCommand {
    if code == 3 {
        ShardCommand::Shutdown
    } else {
        ShardCommand::Inspect {
            run: run(shard, code),
            correlation: u64::from(code),
        }
    }
}

fn response(shard: usize, consumed: u8) -> Option<InspectResponse> {
    commands(consumed)
        .filter(|code| *code != 3)
        .last()
        .map(|code| InspectResponse::NotFound {
            run: run(shard, code),
            correlation: u64::from(code),
        })
}

fn config() -> ShardConfig {
    ShardConfig {
        command_queue_capacity: CAPACITY,
        trace_capacity: 4,
        step_budget_per_tick: 1,
        max_active_runs: 2,
        max_open_gates: 1,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    }
}

fn seed(shard: &mut Shard, i: usize, state: State) -> Case {
    if state.stopped[i] {
        shard.enqueue(ShardCommand::Shutdown)?;
    }
    for code in commands(state.queues[i]) {
        shard.enqueue(command(i, code))?;
    }
    if state.stopped[i] {
        check_condition!(!shard.tick()?);
    }
    Ok(())
}

fn check(shard: &mut Shard, i: usize, state: State, consumed: u8) -> Case {
    check_assert_eq!(shard.is_shutting_down(), state.stopped[i], "{state:?}");
    check_assert_eq!(shard.take_inspect_response(), response(i, consumed));
    let queue = state.queues[i];
    check_assert_eq!(shard.command_queue_len(), commands(queue).count());
    for code in 1..=2 {
        check_assert_eq!(
            usize::try_from(shard.command_queue_pending_for(run(i, code)))?,
            commands(queue).filter(|c| *c == code).count()
        );
    }
    for code in commands(queue) {
        match shard.command_queue.pop() {
            Some(ShardCommand::Inspect {
                run: id,
                correlation,
            }) if code < 3 => {
                check_assert_eq!((id, correlation), (run(i, code), u64::from(code)));
            }
            Some(ShardCommand::Shutdown) if code == 3 => (),
            other => {
                return Err(format!("expected command {code} in {state:?}, got {other:?}").into());
            }
        }
    }
    check_condition!(shard.command_queue.pop().is_none());
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Input {
    Accept(usize, u8),
    Tick(usize, u8),
    Full(usize),
    Stopped(usize),
    Drain,
    Quiesce(usize),
}
type Graph = BTreeMap<(State, Input), (State, u8)>;

fn index(text: &str) -> Case<usize> {
    match text {
        "1" => Ok(0),
        "2" => Ok(1),
        _ => Err(text.to_owned().into()),
    }
}

fn graph() -> Case<(BTreeSet<State>, Graph)> {
    let mut states = BTreeSet::new();
    let mut edges = Graph::new();
    for line in ROWS.lines() {
        let fields = line.split('|').collect::<Vec<_>>();
        let (before, input, after, consumed) = match fields.as_slice() {
            ["S", state] => {
                check_condition!(states.insert(parse(state)?));
                continue;
            }
            ["R", kind, s, src] => {
                let state = parse(src)?;
                let input = match *kind {
                    "S" => Input::Stopped(index(s)?),
                    "F" => Input::Full(index(s)?),
                    _ => return Err(line.into()),
                };
                (state, input, state, 0)
            }
            ["E", kind, s, code, src, dst] => {
                let code = code.parse()?;
                let (input, consumed) = match *kind {
                    "A" => (Input::Accept(index(s)?, code), 0),
                    "T" => (Input::Tick(index(s)?, code), code),
                    "Q" => (Input::Quiesce(index(s)?), code),
                    "G" if *s == "0" && code == 0 => (Input::Drain, 0),
                    _ => return Err(line.into()),
                };
                (parse(src)?, input, parse(dst)?, consumed)
            }
            _ => return Err(line.into()),
        };
        check_condition!(
            edges.insert((before, input), (after, consumed)).is_none(),
            "{line}"
        );
    }
    Ok((states, edges))
}

fn graceful(before: State, mut state: State, edges: &Graph) -> Case {
    check_assert_eq!(
        state,
        State {
            draining: true,
            ..before
        }
    );
    let mut runtime =
        Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::new(2).ok_or("count")?, config())?;
    let mut consumed = [0; 2];
    for (i, shard) in runtime.shards.iter_mut().enumerate() {
        seed(shard, i, before)?;
        if !state.stopped[i] {
            (state, consumed[i]) = *edges
                .get(&(state, Input::Quiesce(i)))
                .ok_or("missing drain edge")?;
        }
    }
    for i in 0..2 {
        for code in 1..=2 {
            check_assert_eq!(runtime.shard_index(run(i, code)), i);
        }
    }
    let report = runtime.shutdown_graceful()?;
    check_assert_eq!(
        report.commands_drained(),
        usize::from(state.processed - before.processed)
    );
    check_assert_eq!(state.stopped, [true, true]);
    let remaining = report.remaining();
    check_assert_eq!(remaining.shards().len(), 2);
    check_assert_eq!(
        remaining.command_queue_depth(),
        usize::from(state.accepted - state.processed)
    );
    check_assert_eq!(
        (
            remaining.active_run_count(),
            remaining.pending_timer_count(),
            remaining.pending_action_count(),
            remaining.pending_ask_count(),
            report.timers_released()
        ),
        (0, 0, 0, 0, 0)
    );
    for (i, shard) in runtime.shards.iter_mut().enumerate() {
        let snapshot = &remaining.shards()[i];
        check_assert_eq!(
            snapshot.command_queue_depth(),
            commands(state.queues[i]).count()
        );
        check_assert_eq!(
            (
                snapshot.active_run_count(),
                snapshot.pending_timer_count(),
                snapshot.pending_action_count(),
                snapshot.pending_ask_count()
            ),
            (0, 0, 0, 0)
        );
        check(shard, i, state, consumed[i])?;
    }
    Ok(())
}

// Compose one NormalTick per ready shard in runtime order. Idle and
// stopped shards stutter. Neither inspect nor shutdown emits a completion.
fn runtime_round(before: State, edges: &Graph, observed: bool) -> Case {
    use super::completion_observation::CompletionObservationSlot;
    let mut runtime =
        Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::new(2).ok_or("count")?, config())?;
    let mut after = before;
    let mut consumed = [0; 2];
    for (i, shard) in runtime.shards.iter_mut().enumerate() {
        seed(shard, i, before)?;
        if !before.stopped[i]
            && let Some(head) = commands(before.queues[i]).next()
        {
            (after, consumed[i]) = *edges
                .get(&(after, Input::Tick(i, head)))
                .ok_or("missing round edge")?;
        }
    }
    let alive = if observed {
        let empty = [CompletionObservationSlot::default(); 2];
        let mut slots = empty;
        let outcome = runtime
            .tick_all_observed(&mut slots)
            .map_err(|e| format!("{e:?}"))?;
        check_assert_eq!(outcome.observation, Ok(()));
        check_assert_eq!(slots, empty);
        outcome.execution?
    } else {
        runtime.tick_all()?
    };
    check_assert_eq!(alive, !after.stopped.contains(&true), "{before:?}");
    for (i, shard) in runtime.shards.iter_mut().enumerate() {
        check(shard, i, after, consumed[i])?;
    }
    Ok(())
}

fn shutdown_directive(before: State, after: State, target: usize, consumed: u8) -> Case {
    let mut runtime =
        Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::new(2).ok_or("count")?, config())?;
    for (i, shard) in runtime.shards.iter_mut().enumerate() {
        seed(shard, i, before)?;
    }
    check_condition!(!runtime.tick_shard(u32::try_from(target)?, super::ShardDirective::Shutdown)?);
    for (i, shard) in runtime.shards.iter_mut().enumerate() {
        check(shard, i, after, if i == target { consumed } else { 0 })?;
    }
    Ok(())
}

fn replay(before: State, input: Input, edges: &Graph) -> Case<State> {
    let &(after, consumed) = edges
        .get(&(before, input))
        .ok_or_else(|| format!("missing {before:?} {input:?}"))?;
    if input == Input::Drain {
        graceful(before, after, edges)?;
        return Ok(after);
    }
    let mut shards = [Shard::new(config())?, Shard::new(config())?];
    for (i, shard) in shards.iter_mut().enumerate() {
        seed(shard, i, before)?;
    }
    let mut expected = before;
    let target = match input {
        Input::Accept(i, code) => {
            shards[i].enqueue(command(i, code))?;
            expected.accepted += 1;
            i
        }
        Input::Tick(i, code) => {
            check_assert_eq!(shards[i].tick()?, code != 3);
            expected.processed += 1;
            i
        }
        Input::Quiesce(i) => {
            shutdown_directive(before, after, i, consumed)?;
            let count = shards[i].quiesce_for_shutdown()?.commands;
            check_assert_eq!(count, commands(consumed).count());
            check_condition!(
                commands(before.queues[i])
                    .take(count)
                    .eq(commands(consumed))
            );
            expected.processed += u8::try_from(count)?;
            i
        }
        Input::Stopped(i) | Input::Full(i) => {
            let error = if before.stopped[i] {
                RuntimeError::ShutdownInProgress
            } else {
                RuntimeError::QueueFull
            };
            for code in 1..=3 {
                check_assert_eq!(
                    shards[i].enqueue(command(i, code)).as_ref().err(),
                    Some(&error)
                );
            }
            i
        }
        Input::Drain => return Err("uncomposed drain".into()),
    };
    expected.queues[target] = after.queues[target];
    expected.stopped[target] = after.stopped[target];
    check_assert_eq!(after, expected);
    for (i, shard) in shards.iter_mut().enumerate() {
        check(shard, i, after, if target == i { consumed } else { 0 })?;
    }
    Ok(after)
}

#[test]
fn scheduler_model_replays_tlc_queues() -> Case {
    let (states, edges) = graph()?;
    let mut seen = BTreeSet::new();
    let mut stack = vec![State::default()];
    let mut count = 0;
    while let Some(state) = stack.pop() {
        if !seen.insert(state) {
            continue;
        }
        let mut step = |input| -> Case {
            stack.push(replay(state, input, &edges)?);
            count += 1;
            Ok(())
        };
        if !state.draining {
            runtime_round(state, &edges, false)?;
            runtime_round(state, &edges, true)?;
            step(Input::Drain)?;
        }
        for (i, queue) in state.queues.into_iter().enumerate() {
            if state.stopped[i] {
                if !state.draining {
                    step(Input::Stopped(i))?;
                }
                continue;
            }
            if !state.draining {
                if commands(queue).count() == CAPACITY {
                    step(Input::Full(i))?;
                } else if state.accepted < ACCEPT_LIMIT {
                    for code in 1..=3 {
                        step(Input::Accept(i, code))?;
                    }
                }
            } else {
                step(Input::Quiesce(i))?;
            }
            if let Some(head) = commands(queue).next() {
                step(Input::Tick(i, head))?;
            }
            if state.draining {
                break;
            }
        }
    }
    check_assert_eq!(count, edges.len());
    check_assert_eq!(seen, states);
    check_assert_eq!(states.len(), 1585);
    Ok(())
}
