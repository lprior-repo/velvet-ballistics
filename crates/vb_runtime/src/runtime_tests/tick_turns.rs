// The shard serves commands, due timers and ready runs in turns, and no
// accepted command can end the tick loop.

use crate::shard::turn::{PATIENCE, Passed};

use crate::test_assertions::TestResult as Check;

/// A ready run gives way `PATIENCE` ticks and a due timer one more, so the tick after
/// that serves it. A command gives way twice.
const TURN_BOUND: u32 = 10;
const COMMAND_BOUND: u32 = 3;

fn text(error: proptest::test_runner::TestCaseError) -> String {
    error.to_string()
}

fn one_shard(config: ShardConfig) -> Check<Runtime> {
    Ok(Runtime::new_for_tests_and_benchmarks_only(
        NonZeroUsize::MIN,
        config,
    )?)
}

fn admit(runtime: &mut Runtime, run: RunId, workflow: vb_core::CompiledWorkflow) -> Check {
    runtime.admit_compiled_submission(run, workflow, &[], CapabilitySet::empty(), &[])?;
    Ok(())
}

fn executed(runtime: &Runtime, run: RunId) -> Check<Option<u64>> {
    Ok(match runtime.snapshot_run(run, 0)? {
        InspectResponse::Found(snapshot) => Some(snapshot.executed),
        InspectResponse::NotFound { .. } => None,
    })
}

fn finish_one(runtime: &mut Runtime, run: RunId) -> Check {
    admit(runtime, run, finished_workflow().ok_or("workflow")?)?;
    check_assert_eq!(runtime.tick_all(), Ok(true));
    check_assert_eq!(executed(runtime, run)?, None);
    Ok(())
}

/// A run that waits `waits` times for zero milliseconds, so its timer is always due.
fn zero_waits(waits: u16) -> Check<vb_core::CompiledWorkflow> {
    let mut nodes = vec![vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    )];
    for step in 1..=waits {
        nodes.push(vb_core::workflow::node(
            StepIdx::new(step),
            CompiledNodeKind::WaitUntil {
                deadline_slot: SlotIdx::ZERO,
            },
            None,
            Some(StepIdx::new(step + 1)),
        ));
    }
    nodes.push(vb_core::workflow::node(
        StepIdx::new(waits + 1),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    ));
    let mut parts = wait_then_finish_workflow().ok_or("workflow")?.to_parts();
    parts.nodes = nodes.into_boxed_slice();
    parts.constants = Box::from([ConstValue::I64(0)]);
    Ok(vb_core::CompiledWorkflow::try_from_parts(parts)?)
}

fn ticks_until(
    runtime: &mut Runtime,
    mut before_each: impl FnMut(&Runtime) -> Check,
    mut done: impl FnMut(&Runtime) -> Check<bool>,
) -> Check<u32> {
    let mut ticks = 0;
    while !done(runtime)? && ticks < 100 {
        before_each(runtime)?;
        check_assert_eq!(runtime.tick_all(), Ok(true));
        ticks += 1;
    }
    Ok(ticks)
}

#[test]
fn commands_without_pause_leave_turns_for_a_ready_run() -> Check {
    let mut runtime = one_shard(runtime_config())?;
    let victim = RunId::new(601);
    admit(
        &mut runtime,
        victim,
        gate_chain_workflow().ok_or("workflow")?,
    )?;
    let ticks = ticks_until(
        &mut runtime,
        |runtime| Ok(runtime.inspect_run(victim, 0)?),
        |runtime| Ok(executed(runtime, victim)? != Some(0)),
    )?;
    check_condition!(ticks <= TURN_BOUND, "first driven at tick {ticks}");
    Ok(())
}

#[test]
fn commands_without_pause_leave_turns_for_a_due_timer() -> Check {
    let mut runtime = one_shard(runtime_config())?;
    let victim = RunId::new(602);
    admit(&mut runtime, victim, zero_waits(1)?)?;
    check_assert_eq!(runtime.tick_all(), Ok(true));
    check_condition!(runtime.shards[0].pending_timer_contains(victim));
    let ticks = ticks_until(
        &mut runtime,
        |runtime| Ok(runtime.inspect_run(victim, 0)?),
        |runtime| Ok(!runtime.shards[0].pending_timer_contains(victim)),
    )?;
    check_condition!(ticks <= TURN_BOUND, "due timer fired at tick {ticks}");
    Ok(())
}

#[test]
fn a_timer_that_is_always_due_leaves_turns_for_a_ready_run() -> Check {
    let mut runtime = one_shard(runtime_config())?;
    let (hog, victim) = (RunId::new(603), RunId::new(604));
    admit(&mut runtime, hog, zero_waits(60)?)?;
    check_assert_eq!(runtime.tick_all(), Ok(true));
    admit(
        &mut runtime,
        victim,
        gate_chain_workflow().ok_or("workflow")?,
    )?;
    let ticks = ticks_until(
        &mut runtime,
        |_| Ok(()),
        |runtime| Ok(executed(runtime, victim)? != Some(0)),
    )?;
    check_condition!(
        ticks <= TURN_BOUND,
        "ready run first driven at tick {ticks}"
    );
    Ok(())
}

#[test]
fn due_timers_and_ready_runs_leave_turns_for_a_command() -> Check {
    let mut runtime = one_shard(runtime_config())?;
    let (hog, chain) = (RunId::new(605), RunId::new(606));
    admit(&mut runtime, hog, zero_waits(60)?)?;
    check_assert_eq!(runtime.tick_all(), Ok(true));
    admit(
        &mut runtime,
        chain,
        gate_chain_workflow().ok_or("workflow")?,
    )?;
    runtime.cancel_run(hog)?;
    let ticks = ticks_until(
        &mut runtime,
        |_| Ok(()),
        |runtime| Ok(executed(runtime, hog)?.is_none()),
    )?;
    check_condition!(ticks <= COMMAND_BOUND, "cancel ran at tick {ticks}");
    Ok(())
}

#[test]
fn a_cancel_of_a_finished_run_is_answered_without_queueing() -> Check {
    let mut runtime = one_shard(runtime_config())?;
    let over = RunId::new(607);
    finish_one(&mut runtime, over)?;
    for _ in 0..100 {
        check_assert_eq!(runtime.cancel_run_from_ipc(over), Ok(()));
    }
    check_assert_eq!(runtime.shards[0].command_queue_len(), 0);
    admit(
        &mut runtime,
        RunId::new(608),
        finished_workflow().ok_or("workflow")?,
    )
}

#[test]
fn cancels_left_behind_by_a_finished_run_do_not_keep_it_queueable() -> Check {
    let mut runtime = one_shard(runtime_config())?;
    let run = RunId::new(609);
    admit(&mut runtime, run, zero_waits(1)?)?;
    check_assert_eq!(runtime.tick_all(), Ok(true));
    runtime.cancel_run_from_ipc(run)?;
    runtime.cancel_run_from_ipc(run)?;
    let queued = runtime.shards[0].command_queue_len();
    check_assert_eq!(queued, 2);
    let _ticks = ticks_until(
        &mut runtime,
        |_| Ok(()),
        |runtime| Ok(executed(runtime, run)?.is_none()),
    )?;
    let left = runtime.shards[0].command_queue_len();
    check_assert_eq!(left, 1);
    check_assert_eq!(runtime.cancel_run_from_ipc(run), Ok(()));
    check_assert_eq!(runtime.shards[0].command_queue_len(), left);
    Ok(())
}

fn retry_limit_from_input() -> Check<vb_core::CompiledWorkflow> {
    let input = |slot, kind| CompiledInputSlot {
        slot: SlotIdx::new(slot),
        kind,
        constraint: CompiledInputConstraint::required(),
    };
    let mut parts = action_then_finish_workflow().ok_or("workflow")?.to_parts();
    parts.nodes = Box::from([
        vb_core::workflow::node(
            StepIdx::ZERO,
            CompiledNodeKind::Do {
                action: ActionId::new(0),
                input: SlotIdx::ZERO,
            },
            Some(SlotIdx::new(1)),
            Some(StepIdx::new(1)),
        ),
        vb_core::workflow::node(
            StepIdx::new(1),
            CompiledNodeKind::RetryCheck {
                policy_slot: SlotIdx::new(2),
                body: StepIdx::ZERO,
                exhausted: StepIdx::new(2),
            },
            None,
            None,
        ),
        vb_core::workflow::node(
            StepIdx::new(2),
            CompiledNodeKind::Finish {
                result: SlotIdx::new(1),
            },
            None,
            None,
        ),
    ]);
    parts.slot_count = 3;
    parts.input_slots = Box::from([input(0, InputSlotKind::Any), input(2, InputSlotKind::Any)]);
    Ok(vb_core::CompiledWorkflow::try_from_parts(parts)?)
}

#[test]
fn a_bad_retry_limit_in_an_input_fails_the_run_and_not_the_tick() -> Check {
    let workflow = retry_limit_from_input()?;
    let cases = [
        (SlotValue::I64(1), 0),
        (SlotValue::I64(65_535), 0),
        (SlotValue::I64(0), 1),
        (SlotValue::I64(-1), 1),
        (SlotValue::I64(65_536), 1),
        (SlotValue::Bool(true), 1),
    ];
    for (limit, failed) in cases {
        let journal = Arc::new(VolatileRuntimeJournal::new());
        let mut runtime = Runtime::new(NonZeroUsize::MIN, runtime_config(), journal.clone())?;
        let run = RunId::new(610);
        runtime.admit_compiled_submission(
            run,
            workflow.clone(),
            &[(SlotIdx::ZERO, SlotValue::I64(0)), (SlotIdx::new(2), limit)],
            crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            &crate::shard::tests::test_fixtures::contracts_through(ActionId::new(0)),
        )?;
        check_assert_eq!(runtime.tick_all(), Ok(true), "limit {limit:?}");
        check_assert_eq!(
            runtime.counters_snapshot().runs_failed,
            failed,
            "limit {limit:?}"
        );
        check_assert_eq!(
            executed(&runtime, run)?.is_none(),
            failed == 1,
            "limit {limit:?}"
        );
        let rows = journal
            .snapshot()?
            .iter()
            .filter(|event| matches!(event, RuntimeJournalEvent::RunFailed { .. }))
            .count();
        check_assert_eq!(u64::try_from(rows)?, failed, "limit {limit:?}");
        check_assert_eq!(runtime.tick_all(), Ok(true), "limit {limit:?}");
    }
    Ok(())
}

/// A run suspended on an action, with one open bound gate for each id.
fn run_with_gates(run: RunId, gates: &[u64]) -> Check<(Runtime, Arc<GateDecisionTestJournal>)> {
    let journal = GateDecisionTestJournal::shared();
    let mut runtime = Runtime::new(NonZeroUsize::MIN, runtime_config(), journal.clone())?;
    let mut parts = suspended_workflow().ok_or("workflow")?.to_parts();
    if let Some(node) = parts.nodes.first_mut() {
        node.kind = CompiledNodeKind::Do {
            action: ActionId::new(1),
            input: SlotIdx::ZERO,
        };
    }
    runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        vb_core::CompiledWorkflow::try_from_parts(parts)?,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        CapabilitySet::from_grants(Box::from([
            contract_required_capability(ActionId::new(0)),
            contract_required_capability(ActionId::new(1)),
        ])),
        crate::shard::tests::test_fixtures::contracts_through(ActionId::new(1)),
    )?;
    check_assert_eq!(runtime.tick_all(), Ok(true));
    let shard = runtime.shards.first_mut().ok_or("shard")?;
    check_condition!(shard.pending_action_get(run).is_some());
    let state = shard.run_state_get_mut(run).ok_or("state")?;
    let admission = state.admission.take().ok_or("admission")?;
    state.admission = Some(admission.with_policy_pin(vb_storage::RunPolicyPin::Pinned(
        WorkflowDigest::from_bytes([5; 32]),
    )));
    for id in gates {
        let mut gate = bound_gate_fixture(&runtime, run, *id).map_err(text)?;
        gate.gate.action = ActionId::new(1);
        runtime.open_bound_gate(run, gate, 0, gate_person("bob").map_err(text)?)?;
        check_assert_eq!(runtime.tick_all(), Ok(true), "open {id}");
    }
    Ok((runtime, journal))
}

#[test]
fn approving_one_of_two_gates_keeps_the_run_suspended_and_the_shard_serving() -> Check {
    for local_socket in [true, false] {
        let run = RunId::new(611);
        let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(1_000);
        let (mut runtime, journal) = run_with_gates(run, &[7, 8])?;
        let ticket = runtime.shards[0].pending_action_get(run);
        for (id, left) in [(7, Some(GateId::new(8))), (8, None)] {
            let input = gate_input_fixture(id, GateDecision::Approve).map_err(text)?;
            if local_socket {
                runtime.submit_bound_gate_decision_from_local_socket(run, input)?;
            } else {
                runtime.submit_bound_gate_decision(run, input)?;
            }
            check_assert_eq!(runtime.tick_all(), Ok(true), "approve {id}");
            let shard = &runtime.shards[0];
            check_assert_eq!(shard.open_gate_for(run), left);
            check_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Resumable));
            check_assert_eq!(shard.pending_action_get(run), ticket);
        }
        check_assert_eq!(journal.bound_decisions()?.len(), 2);
    }
    Ok(())
}

#[test]
fn a_gate_reason_too_large_for_the_journal_is_refused_before_anything_is_written() -> Check {
    for decision in [
        GateDecision::Approve,
        GateDecision::Deny,
        GateDecision::RequestMoreEvidence,
    ] {
        let run = RunId::new(612);
        let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(1_000);
        let (mut runtime, journal) = run_with_gates(run, &[7])?;
        let mut input = gate_input_fixture(7, decision).map_err(text)?;
        input.reason = Some("x".repeat(1_048_000));
        let refused = runtime.submit_bound_gate_decision_from_local_socket(run, input.clone());
        check_condition!(
            matches!(refused, Err(RuntimeError::GateEvaluationFailed { .. })),
            "{decision:?}: {refused:?}"
        );
        // The shard checks again, for a caller that skipped the request check.
        let sequence = runtime.shards[0].journal_sequence_for(run);
        runtime.shards[0].enqueue(crate::shard::ShardCommand::SubmitBoundGateDecision {
            run,
            input,
            operator_trust: OperatorTrust::LocalSocketClaim,
        })?;
        check_assert_eq!(runtime.tick_all(), Ok(true), "{decision:?}");
        let shard = &runtime.shards[0];
        check_assert_eq!(shard.journal_sequence_for(run), sequence);
        check_assert_eq!(shard.open_gate_for(run), Some(GateId::new(7)));
        check_condition!(shard.run_state_contains(run));
        check_assert_eq!(journal.bound_decisions()?.len(), 0);
    }
    Ok(())
}

/// A run whose timer is far away until the caller moves it.
fn long_wait() -> Check<vb_core::CompiledWorkflow> {
    let mut parts = zero_waits(1)?.to_parts();
    parts.constants = Box::from([ConstValue::I64(1_000_000)]);
    Ok(vb_core::CompiledWorkflow::try_from_parts(parts)?)
}

/// One shard holding exactly the waiting work of a model state.
fn shard_with(commands: usize, timers: usize, runs: usize) -> Check<Runtime> {
    let mut runtime = one_shard(runtime_config())?;
    for index in 0..timers {
        let run = RunId::new(700 + u64::try_from(index)?);
        admit(&mut runtime, run, long_wait()?)?;
        check_assert_eq!(runtime.tick_all(), Ok(true));
        let shard = runtime.shards.first_mut().ok_or("shard")?;
        let mut timer = shard.pending_timer_get(run).ok_or("timer")?;
        timer.deadline = std::time::Instant::now();
        shard.pending_timer_insert(run, timer)?;
    }
    for index in 0..runs {
        let run = RunId::new(710 + u64::try_from(index)?);
        admit(&mut runtime, run, finished_workflow().ok_or("workflow")?)?;
    }
    for _ in 0..commands {
        runtime.inspect_run(RunId::new(799), 0)?;
    }
    Ok(runtime)
}

fn waiting_work(runtime: &Runtime) -> [usize; 3] {
    let shard = &runtime.shards[0];
    let timers = shard.pending_timer_iter().count();
    [
        shard.command_queue_len(),
        timers,
        shard.active_run_count() - timers,
    ]
}

#[test]
fn tick_turns_replay_every_tlc_tick_on_a_real_shard() -> Check {
    check_assert_eq!(PATIENCE, 8, "specs/tla/TickTurns.cfg checks this patience");
    let mut rows = 0;
    for line in include_str!("../../tests/fixtures/tick_turns.txt").lines() {
        let fields = line.split('|').collect::<Vec<_>>();
        let (before, rest) = fields.split_first_chunk::<5>().ok_or(line)?;
        let (served, after) = rest.split_first().ok_or(line)?;
        let after: [&str; 5] = after.try_into()?;
        let state = |[timer, run, c, t, r]: [&str; 5]| -> Check<(Passed, [usize; 3])> {
            let passed = Passed {
                timer: timer.parse()?,
                run: run.parse()?,
            };
            Ok((passed, [c.parse()?, t.parse()?, r.parse()?]))
        };
        let (passed, [commands, timers, runs]) = state(*before)?;
        let mut runtime = shard_with(commands, timers, runs)?;
        check_assert_eq!(waiting_work(&runtime), [commands, timers, runs], "{line}");
        runtime.shards[0].control.passed = passed;
        check_assert_eq!(runtime.tick_all(), Ok(true), "{line}");
        let left = waiting_work(&runtime);
        check_assert_eq!(
            (runtime.shards[0].control.passed, left),
            state(after)?,
            "{line}"
        );
        let taken = ["Command", "Timer", "Run"]
            .into_iter()
            .zip([commands, timers, runs].into_iter().zip(left))
            .find_map(|(class, (before, after))| (before != after).then_some(class));
        check_assert_eq!(taken.unwrap_or("None"), *served, "{line}");
        rows += 1;
    }
    check_assert_eq!(rows, 204);
    Ok(())
}
/// Two clients decide the same gate before the shard runs either decision. Both
/// were told "accepted", so the second one is dropped, not raised as an error.
#[test]
fn a_socket_gate_decision_that_lost_its_gate_is_dropped_and_the_shard_serves_on() -> Check {
    for (first, wrong_role) in [
        (GateDecision::Approve, false),
        (GateDecision::Deny, false),
        (GateDecision::Approve, true),
    ] {
        let run = RunId::new(613);
        let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(1_000);
        let (mut runtime, journal) = run_with_gates(run, &[7])?;
        let mut second = gate_input_fixture(7, GateDecision::Approve).map_err(text)?;
        if wrong_role {
            second.approver_role = ApproverRole::new("bystander".to_string()).ok_or("role")?;
            runtime.submit_bound_gate_decision_from_local_socket(run, second)?;
            runtime.submit_bound_gate_decision_from_local_socket(
                run,
                gate_input_fixture(7, first).map_err(text)?,
            )?;
        } else {
            runtime.submit_bound_gate_decision_from_local_socket(
                run,
                gate_input_fixture(7, first).map_err(text)?,
            )?;
            runtime.submit_bound_gate_decision_from_local_socket(run, second)?;
        }
        for _ in 0..3 {
            check_assert_eq!(runtime.tick_all(), Ok(true), "{first:?} {wrong_role}");
        }
        check_assert_eq!(runtime.shards[0].command_queue_len(), 0);
        check_assert_eq!(
            journal.bound_decisions()?.len(),
            1,
            "{first:?} {wrong_role}"
        );
    }
    Ok(())
}

fn gate_answer(text: &str) -> Check<(u64, GateDecision)> {
    let (id, decision) = text.split_once(':').ok_or("answer")?;
    let decision = match decision {
        "Approve" => GateDecision::Approve,
        "Deny" => GateDecision::Deny,
        "MoreEvidence" => GateDecision::RequestMoreEvidence,
        other => return Err(format!("unknown decision {other}").into()),
    };
    Ok((id.parse()?, decision))
}

/// Gives one answer over the socket path and says what its sender was told.
fn answer_gate(runtime: &mut Runtime, run: RunId, answer: &str) -> Check<(&'static str, bool)> {
    let (id, decision) = gate_answer(answer)?;
    let input = gate_input_fixture(id, decision).map_err(text)?;
    let told = match runtime.submit_bound_gate_decision_from_local_socket(run, input) {
        Ok(_) => "Written",
        Err(RuntimeError::GateNotOpen { .. }) if runtime.shards[0].run_state_contains(run) => {
            "NotOpen"
        }
        Err(RuntimeError::GateNotOpen { .. } | RuntimeError::RunNotFound) => "RunGone",
        Err(other) => return Err(other.into()),
    };
    // A failing tick stops the server for every run.
    let alive = runtime.tick_all()?;
    Ok((told, alive))
}

/// Replays specs/tla/GatePair.tla: every history of answers to two open gates.
#[test]
fn two_open_gates_replay_every_tlc_history() -> Check {
    let fixture = include_str!("../../tests/fixtures/gate_pair.txt");
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(1_000);
    let run = RunId::new(613);
    for row in fixture.lines() {
        let fields: Vec<&str> = row.split('|').collect();
        let [answers, told, state, open, written, _server] = fields.as_slice() else {
            return Err(format!("malformed row: {row}").into());
        };
        let (mut runtime, journal) = run_with_gates(run, &[7, 8])?;
        let ticket = runtime.shards[0].pending_action_get(run);
        let mut last = "";
        for answer in answers.split(',') {
            (last, _) = answer_gate(&mut runtime, run, answer)?;
        }
        let shard = &runtime.shards[0];
        let left = shard.open_gate_count(run);
        let after = match (shard.run_state_contains(run), left) {
            (false, _) => "Failed",
            (true, 0) => "Acting",
            (true, _) => "Gated",
        };
        check_assert_eq!((last, after), (*told, *state), "{row}");
        check_assert_eq!(left, open.parse::<u64>()?, "{row}");
        check_assert_eq!(
            journal.bound_decisions()?.len(),
            written.parse::<usize>()?,
            "{row}"
        );
        let wanted_ticket = if after == "Failed" { None } else { ticket };
        check_assert_eq!(shard.pending_action_get(run), wanted_ticket, "{row}");
    }
    check_assert_eq!(fixture.lines().count(), 150);
    Ok(())
}
