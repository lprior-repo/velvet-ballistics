// What a checkpoint would have to hold, measured on nine real workflows.
//
// One engine runs without a stop. After every tick its run is taken apart into the parts
// that `run_continuation` and `run_checkpoint` both store: frame, values, collect state,
// attempts, journal bytes. Two more servers start from the rows written so far. One
// replays all of them. The other gets the stored parts in place of the replayed ones, and
// everything else (ticket, deadline, question, tokens, origin, next row) from the rows,
// because no checkpoint of today holds that. Both then go on to the end and must agree
// after every tick. Rows behind a checkpoint are not covered: nothing can replay them yet.

use crate::journal::StorageRuntimeJournal;
use crate::primitives::collect::{
    CollectStates, CollectStatesCheckpointV1, install_deterministic_time_source_for_test,
};
use crate::recovery::RuntimeRecoveryProduct;
use crate::runtime::PolicyAuthority;
use crate::runtime::tlc_paths::Check;
use std::collections::{BTreeMap, BTreeSet};
use vb_core::CompiledWorkflow;
use vb_core::frame::{RunFrame, RunFrameCheckpointV1};
use vb_core::time::DeterministicTimeSource;
use vb_core::value_store::ValueStoreCheckpointV1;
use vb_storage::{FjallJournal, JournalEvent as J, RunInputsRecord};

const RUN: RunId = RunId::new(43_043);
const ADMISSION_ROWS: usize = 4;
const TURNS: usize = 200;
/// Longer than every timer of the plans.
const PAUSE: Duration = Duration::from_millis(101);

macro_rules! plan {
    ($name:literal, $failures:literal) => {
        (
            $name,
            include_str!(concat!("../../tests/fixtures/checkpoint/", $name, ".hex")),
            $failures,
        )
    };
}

/// Plan, compiled bytes, and how many attempts of one action call fail.
const PLANS: [(&str, &str, u16); 9] = [
    plan!("wait", 0),
    plan!("question", 0),
    plan!("timed_question", 0),
    plan!("retry_now", 2),
    plan!("retry_later", 2),
    plan!("handler", 1),
    plan!("collect", 0),
    plan!("lanes", 0),
    plan!("serial_loop", 1),
];

/// `what the run waits for|part`, for each part in which a restarted engine differs from the
/// one that never stopped. A restart by full replay is what a checkpoint is measured
/// against, so none of these is a fault of a checkpoint. `replay alone` would name what the
/// driver refuses that a checkpoint would have to be continued by.
///
/// - counted steps: a statistic that starts again with the server.
/// - execution mode: a pending action is looked up first after a restart, on purpose.
/// - timer: a retry is due one millisecond earlier after a restart.
/// - tokens: the failed ticket of the last retry is dropped, and a run without actions
///   gets an entry that counts none.
const GAPS: &[&str] = &[
    "action|counted steps",
    "action|execution mode",
    "action|tokens",
    "nothing|tokens",
    "question|counted steps",
    "question|tokens",
    "timed question|counted steps",
    "timed question|tokens",
    "timer|counted steps",
    "timer|timer",
    "timer|tokens",
];

/// How many pauses of each kind were compared.
const PAUSES: [(&str, usize); 5] = [
    ("action", 15),
    ("nothing", 49),
    ("question", 2),
    ("timed question", 1),
    ("timer", 5),
];

type Clock = (Instant, u64);
type Parts = BTreeMap<&'static str, String>;

struct World {
    _dir: tempfile::TempDir,
    db: Arc<FjallJournal>,
    runtime: Runtime,
    clock: Clock,
}

struct Point {
    rows: usize,
    clock: Clock,
    waits_for: String,
    parts: Parts,
    stored: Vec<u8>,
}

type Stored = (
    RunFrameCheckpointV1,
    ValueStoreCheckpointV1,
    CollectStatesCheckpointV1,
    Box<[u16]>,
    u64,
);

fn load(hex: &str) -> Check<CompiledWorkflow> {
    let digits: Vec<u8> = hex
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    let bytes = digits
        .chunks(2)
        .map(|pair| Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?))
        .collect::<Check<Vec<u8>>>()?;
    let parts: WorkflowParts = postcard::from_bytes(&bytes)?;
    Ok(vb_core::workflow::try_from_parts_detected(parts)?)
}

fn contracts(plan: &CompiledWorkflow) -> Box<[ActionContract]> {
    let acts = (0..plan.node_count()).any(|raw| {
        plan.node(StepIdx::new(raw))
            .is_some_and(|node| matches!(node.kind, CompiledNodeKind::Do { .. }))
    });
    let contract = ActionContract {
        required_capabilities: Box::default(),
        ..action_contract(ActionId::new(0), 1, 1)
    };
    if acts {
        Box::from([contract])
    } else {
        Box::default()
    }
}

/// A server on an empty journal that knows the plan. One tick runs one step.
fn world(plan: &CompiledWorkflow, clock: Clock) -> Check<World> {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    vb_storage::submit_artifact_with_contracts(&db, plan, RuntimePolicy::Strict, &contracts(plan))?;
    let config = ShardConfig {
        policy: RuntimePolicy::Strict,
        step_budget_per_tick: 1,
        ..runtime_config()
    };
    let journal = StorageRuntimeJournal::shared_strict(db.clone());
    let runtime = Runtime::new(NonZeroUsize::MIN, config, journal)?;
    Ok(World {
        _dir: dir,
        db,
        runtime,
        clock,
    })
}

fn restarted(
    plan: &CompiledWorkflow,
    rows: &[J],
    inputs: &RunInputsRecord,
    clock: Clock,
) -> Check<World> {
    let world = world(plan, clock)?;
    let (admission, rest) = rows.split_at(ADMISSION_ROWS);
    let durability = vb_storage::DurabilityProfile::Strict;
    world
        .db
        .append_runtime_admission_batch(admission, inputs, durability)?;
    if !rest.is_empty() {
        world.db.append_strict_batch(rest)?;
    }
    Ok(world)
}

fn timed<T>(clock: Clock, act: impl FnOnce() -> T) -> T {
    with_test_time(clock.0, Some(clock.1), act)
}

/// Lets the outside world do the one thing the run waits for, and ticks once.
fn turn(world: &mut World, plan: &CompiledWorkflow, failures: u16) -> Check {
    let shard = &world.runtime.shards[0];
    if let Some(timer) = shard.pending_timer_get(RUN)
        && shard.current_pending_ask_ticket(RUN).is_none()
    {
        check_condition!(timer.deadline <= world.clock.0 + PAUSE);
        world.clock.0 += PAUSE;
        world.clock.1 += u64::try_from(PAUSE.as_millis())?;
    }
    let value = SlotValue::I64(7);
    let encoded_len = encoded_len(&value);
    timed(world.clock, || -> Check {
        let shard = &world.runtime.shards[0];
        if let Some(ticket) = shard.pending_action_get(RUN) {
            if ticket.attempt <= failures {
                let failure = ActionFailureCode::Timeout.into();
                world.runtime.fail_action_from_ipc(ticket, failure)?;
            } else {
                let node = plan.node(ticket.step).ok_or("no node")?;
                let output = ActionOutputReady {
                    output_slot: node.output.slot().ok_or("no output")?,
                    value,
                    taint: Taint::Clean,
                    encoded_len,
                };
                world.runtime.complete_action_from_ipc(ticket, output)?;
            }
        } else if let Some(ticket) = shard.current_pending_ask_ticket(RUN) {
            world.runtime.answer_ask_from_ipc(AskAnswer {
                ticket,
                answer_slot: ticket.answer_slot(),
                value,
                taint: Taint::Clean,
                encoded_len,
            })?;
        }
        world.runtime.tick_all()?;
        Ok(())
    })
}

fn waits_for(world: &World) -> String {
    let shard = &world.runtime.shards[0];
    let timer = shard.pending_timer_get(RUN).map(|timer| timer.step);
    let asking = shard.current_pending_ask_ticket(RUN).is_some();
    match (shard.pending_action_get(RUN), asking, timer) {
        (Some(_), ..) => "action",
        (None, true, Some(_)) => "timed question",
        (None, true, None) => "question",
        (None, false, Some(_)) => "timer",
        (None, false, None) => "nothing",
    }
    .to_owned()
}

/// Everything the engine holds for the run, by part.
fn parts(world: &World) -> Parts {
    let shard = &world.runtime.shards[0];
    let Some(state) = shard.run_state_get(RUN) else {
        return Parts::from([("over", String::new())]);
    };
    let frame = state.frame.checkpoint_v1();
    let timer = shard.pending_timer_get(RUN).map(|timer| {
        let left = timer.deadline.saturating_duration_since(world.clock.0);
        (timer.step, timer.kind, timer.generation, left)
    });
    Parts::from([
        ("pc", format!("{:?}", frame.pc)),
        ("executed", format!("{:?}", frame.executed)),
        ("steps", format!("{:?}", frame.states)),
        ("slots", format!("{:?} {:?}", frame.slots, frame.taint)),
        (
            "lanes",
            format!(
                "{:?}/{:?}",
                frame.parallel_in_flight, frame.max_parallel_in_flight
            ),
        ),
        ("values", format!("{:?}", state.store.checkpoint_v1())),
        (
            "collect",
            format!("{:?}", state.collect_states.checkpoint_v1()),
        ),
        ("action attempts", format!("{:?}", state.action_attempts)),
        (
            "journal bytes",
            format!("{:?}", state.journal_bytes_written),
        ),
        ("run attempt", format!("{:?}", state.run_attempt)),
        ("origin", format!("{:?}", state.run_started_millis)),
        ("admission", format!("{:?}", state.admission)),
        ("contracts", format!("{:?}", state.action_contracts)),
        (
            "execution mode",
            format!("{:?}", state.registered_execution),
        ),
        (
            "runtime state",
            format!("{:?}", shard.runtime_state_get(RUN)),
        ),
        ("timer", format!("{timer:?}")),
        ("ticket", format!("{:?}", shard.pending_action_get(RUN))),
        (
            "question",
            format!("{:?}", shard.current_pending_ask_ticket(RUN)),
        ),
        ("tokens", format!("{:?}", shard.fencing_tokens)),
        ("next row", format!("{:?}", shard.journal_seq_get(RUN))),
        (
            "quota",
            format!(
                "{:?} {:?}",
                shard.charged_quotas.get(&RUN),
                shard.ledger.active_usage
            ),
        ),
        (
            "counted steps",
            format!("{:?}", shard.control.accounted_executed_steps.get(&RUN)),
        ),
    ])
}

fn store(world: &World) -> Check<Vec<u8>> {
    let Some(state) = world.runtime.shards[0].run_state_get(RUN) else {
        return Ok(Vec::new());
    };
    let stored: Stored = (
        state.frame.checkpoint_v1(),
        state.store.checkpoint_v1(),
        state.collect_states.checkpoint_v1(),
        state.action_attempts.clone(),
        state.journal_bytes_written,
    );
    Ok(postcard::to_allocvec(&stored)?)
}

fn point(world: &World) -> Check<Point> {
    Ok(Point {
        rows: world.db.events_for_run_full(RUN)?.len(),
        clock: world.clock,
        waits_for: waits_for(world),
        parts: parts(world),
        stored: store(world)?,
    })
}

/// A server that has the run in its queue.
fn submitted(plan: &CompiledWorkflow) -> Check<World> {
    let live = world(plan, (Instant::now(), 1_000))?;
    let inputs = plan.input_slots().iter();
    let inputs = inputs.map(|input| (input.slot, SlotValue::I64(19)));
    timed(live.clock, || {
        live.runtime.submit_direct_with_inputs_grants_and_contracts(
            RUN,
            plan.clone(),
            inputs.collect(),
            CapabilitySet::empty(),
            contracts(plan),
        )
    })?;
    Ok(live)
}

fn uninterrupted(plan: &CompiledWorkflow, failures: u16) -> Check<(World, Vec<Point>)> {
    let mut live = submitted(plan)?;
    let mut points = Vec::new();
    for _ in 0..TURNS {
        turn(&mut live, plan, failures)?;
        points.push(point(&live)?);
        if points.last().is_some_and(|point| point.stored.is_empty()) {
            return Ok((live, points));
        }
    }
    Err("the run never ended".into())
}

/// Recovers the run from all its rows, or puts the stored parts in their place.
fn recover(world: &mut World, stored: Option<&[u8]>) -> Check {
    timed(world.clock, || -> Check {
        let product = match world.runtime.recover_product(RUN)? {
            RuntimeRecoveryProduct::Resumable(product) => product,
            other => {
                return Err(format!("not resumable: {:?}", other.cannot_resume_reason()).into());
            }
        };
        let mut command = world
            .runtime
            .recover_command(*product, PolicyAuthority::Runtime)?;
        if let Some(bytes) = stored {
            let (frame, values, collect, attempts, journal_bytes): Stored =
                postcard::from_bytes(bytes)?;
            if let Some(retry) = command.retry_checkpoint.as_mut() {
                // The row of a retry timer brings its own state. It must be the stored one.
                check_assert_eq!(
                    (&retry.value_store, &retry.collect_states),
                    (&values, &collect)
                );
                check_assert_eq!(retry.journal_bytes_written, journal_bytes);
            } else {
                command.frame =
                    RunFrame::from_checkpoint_v1(frame).map_err(|error| format!("{error:?}"))?;
                command.restored_store = Some(values);
                command.collect_states = CollectStates::from_checkpoint_v1(collect)
                    .map_err(|error| format!("{error:?}"))?;
                command.recovered_action_attempts = Some(attempts);
                command.recovered_journal_bytes_written = Some(journal_bytes);
            }
        }
        world.runtime.shards[0].handle_recover(command)?;
        Ok(())
    })
}

fn differing(left: &Parts, right: &Parts) -> Vec<&'static str> {
    left.keys()
        .chain(right.keys())
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|part| left.get(part) != right.get(part))
        .collect()
}

/// Whether the replay driver alone, without the summaries around it, rebuilds the live
/// frame and values. A checkpoint can only be continued by that driver.
fn replays_alone(workflow: &CompiledWorkflow, rows: &[J], here: &Point) -> Result<(), String> {
    let replay = vb_storage::recovery::replay_retried_run(rows, workflow, &[], None, &[])
        .map_err(|error| {
            let error = error.to_string();
            error.rsplit(": ").next().unwrap_or(&error).to_owned()
        })?
        .replay;
    let (frame, values, ..): Stored =
        postcard::from_bytes(&here.stored).map_err(|error| error.to_string())?;
    if replay.frame.checkpoint_v1() != frame {
        return Err("another frame".to_owned());
    }
    if replay.store != values {
        return Err("other values".to_owned());
    }
    Ok(())
}

fn compare_from(
    plan: (&CompiledWorkflow, u16),
    points: &[Point],
    at: usize,
    history: (&[J], &RunInputsRecord),
    gaps: &mut BTreeSet<String>,
) -> Check {
    let (workflow, failures) = plan;
    let (all, inputs) = history;
    let here = &points[at];
    let rows = all.get(..here.rows).ok_or("rows")?;
    if let Err(reason) = replays_alone(workflow, rows, here) {
        gaps.insert(format!("{}|replay alone: {reason}", here.waits_for));
    }
    let mut full = restarted(workflow, rows, inputs, here.clock)?;
    recover(&mut full, None)?;
    let mut kept = restarted(workflow, rows, inputs, here.clock)?;
    recover(&mut kept, Some(&here.stored))?;
    // Recovery drives a run that waits for nothing, so it is one tick ahead.
    let first = if here.waits_for == "nothing" {
        at + 1
    } else {
        at
    };
    for live in &points[first..] {
        for part in differing(&live.parts, &parts(&full)) {
            gaps.insert(format!("{}|{part}", here.waits_for));
        }
        let apart = differing(&parts(&kept), &parts(&full));
        check_condition!(
            apart.is_empty(),
            "the checkpoint differs from a full replay in {apart:?}"
        );
        if live.stored.is_empty() {
            break;
        }
        turn(&mut full, workflow, failures)?;
        turn(&mut kept, workflow, failures)?;
    }
    let (full, kept) = (
        full.db.events_for_run_full(RUN)?,
        kept.db.events_for_run_full(RUN)?,
    );
    check_condition!(full == all, "a restarted run writes other rows");
    check_condition!(kept == full, "a run from a checkpoint writes other rows");
    Ok(())
}

type Compared = (BTreeSet<String>, BTreeMap<String, usize>);

/// Compares every pause of one plan. Returns the gaps and how often the run paused for what.
fn compare_plan(hex: &str, failures: u16) -> Check<Compared> {
    // A collect has a clock of its own. This thread ends with the plan.
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let workflow = load(hex)?;
    let (live, points) = uninterrupted(&workflow, failures)?;
    let rows = live.db.events_for_run_full(RUN)?;
    check_condition!(
        matches!(rows.last(), Some(J::RunFinished { .. })),
        "{:?}",
        rows.last()
    );
    let inputs = live.db.run_inputs(RUN)?.ok_or("run inputs")?;
    let mut compared = Compared::default();
    for at in 0..points.len() - 1 {
        let waits_for = &points[at].waits_for;
        *compared.1.entry(waits_for.clone()).or_default() += 1;
        compare_from(
            (&workflow, failures),
            &points,
            at,
            (&rows, &inputs),
            &mut compared.0,
        )
        .map_err(|error| format!("after tick {at} ({waits_for}): {error}"))?;
    }
    Ok(compared)
}

#[test]
fn a_checkpoint_at_every_pause_agrees_with_a_full_replay() -> Check {
    let compared = std::thread::scope(|scope| {
        let plans = PLANS.map(|(name, hex, failures)| {
            let compare = move || compare_plan(hex, failures).map_err(|error| error.to_string());
            (name, scope.spawn(compare))
        });
        plans.map(|(name, plan)| (name, plan.join()))
    });
    let mut gaps = BTreeSet::new();
    let mut pauses = BTreeMap::<String, usize>::new();
    for (name, plan) in compared {
        let plan = plan.map_err(|_| format!("{name}: see the panic above"))?;
        let (new, paused) = plan.map_err(|error| format!("{name}: {error}"))?;
        gaps.extend(new);
        for (waits_for, count) in paused {
            *pauses.entry(waits_for).or_default() += count;
        }
    }
    check_assert_eq!(Vec::from_iter(gaps.iter().map(String::as_str)), GAPS);
    let pauses = pauses.iter().map(|(kind, count)| (kind.as_str(), *count));
    check_assert_eq!(Vec::from_iter(pauses), PAUSES);
    Ok(())
}
