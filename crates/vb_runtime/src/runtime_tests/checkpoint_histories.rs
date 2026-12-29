// Histories for the recording and for the checkpoints: the nine plans driven to their end,
// a group with a secret input, and runs that an operator retried, asked about or stopped.

use vb_core::manual_gate as gate;

/// What the outside world does to a run besides serving it.
#[derive(Clone, Copy, PartialEq)]
enum Script {
    Plain,
    /// Everything fails in the first attempt, and an operator starts the run again.
    Retry,
    /// Two gates are opened, one after the other. The first is handed on.
    Gates,
    Cancel(usize),
    Kill(usize),
}

#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    hex: &'static str,
    failures: u16,
    script: Script,
}

const fn case(name: &'static str, plan: usize, failures: u16, script: Script) -> Case {
    Case {
        name,
        hex: PLANS[plan].1,
        failures,
        script,
    }
}

const TOGETHER: &str = include_str!("../../tests/fixtures/checkpoint/together.hex");
const CASES: [Case; 19] = [
    case("wait", 0, 0, Script::Plain),
    case("question", 1, 0, Script::Plain),
    case("timed_question", 2, 0, Script::Plain),
    case("retry_now", 3, 2, Script::Plain),
    case("retry_later", 4, 2, Script::Plain),
    case("handler", 5, 1, Script::Plain),
    case("collect", 6, 0, Script::Plain),
    case("lanes", 7, 0, Script::Plain),
    case("serial_loop", 8, 1, Script::Plain),
    Case {
        name: "together",
        hex: TOGETHER,
        failures: 1,
        script: Script::Plain,
    },
    Case {
        name: "together_given_up",
        hex: TOGETHER,
        failures: 2,
        script: Script::Plain,
    },
    case("retried_now", 3, 1, Script::Retry),
    case("retried_later", 4, 1, Script::Retry),
    case("retried_question", 2, 0, Script::Retry),
    case("gates_in_wait", 0, 0, Script::Gates),
    case("gates_in_loop", 8, 1, Script::Gates),
    case("cancelled_action", 3, 1, Script::Cancel(3)),
    case("cancelled_timer", 4, 1, Script::Cancel(4)),
    case("killed_question", 1, 0, Script::Kill(3)),
];

fn person(name: &str) -> Check<gate::ApproverId> {
    Ok(gate::ApproverId::new(name.to_owned()).ok_or("person")?)
}

fn role() -> Check<gate::ApproverRole> {
    Ok(gate::ApproverRole::new("release".to_owned()).ok_or("role")?)
}

const fn mark(byte: u8) -> gate::GateDigest {
    gate::GateDigest::from_bytes([byte; 32])
}

fn open_gate(world: &World, id: u64) -> Check {
    open_run_gate(world, id, RUN, 0)
}

fn open_run_gate(world: &World, id: u64, run: RunId, home: usize) -> Check {
    let state = world.runtime.shards[home]
        .run_state_get(run)
        .ok_or("no run for a gate")?;
    let admission = state.admission.as_ref().ok_or("admission")?;
    let vb_storage::RunPolicyPin::Pinned(policy) = admission.policy_pin() else {
        return Err("policy".into());
    };
    let vb_storage::RunInputBinding::Digest(input) = admission.input_digest() else {
        return Err("input".into());
    };
    let bound = |digest: WorkflowDigest| gate::GateDigest::from_bytes(digest.as_bytes());
    let opened = gate::BoundManualGate {
        gate: gate::ManualGate {
            id: gate::GateId::new(id),
            run,
            action: ActionId::new(9),
            risk: gate::RiskClass::High,
            compensatable: false,
            required_role: role()?,
            separation_of_duties: gate::SeparationOfDuties::DistinctFromRequester,
            evidence_bundle_digest: mark(1),
            prompt_digest: mark(2),
            timeout_ms: 3_600_000,
            escalation_policy_digest: mark(3),
            break_glass_allowed: true,
            approval_reason_required: true,
        },
        binding: gate::GateBinding {
            artifact_digest: bound(admission.artifact_digest()),
            policy_digest: bound(policy),
            input_digest: bound(input),
            attempt: state.run_attempt.get(),
        },
    };
    world
        .runtime
        .open_bound_gate(run, opened, world.clock.1, person("asks")?)?;
    Ok(())
}

fn decide(world: &World, id: u64, decision: gate::GateDecision, who: &str) -> Check {
    decide_run(world, id, decision, who, RUN)
}

fn decide_run(
    world: &World,
    id: u64,
    decision: gate::GateDecision,
    who: &str,
    run: RunId,
) -> Check {
    let handed_on = decision == gate::GateDecision::Delegate;
    let input = gate::GateDecisionInput {
        gate: gate::GateId::new(id),
        decision,
        approver: person(who)?,
        approver_role: role()?,
        requester: person("asks")?,
        reason: Some("seen".to_owned()),
        evidence_shown: true,
        evidence_bundle_digest: mark(1),
        delegated_to: handed_on.then(|| person("delegate")).transpose()?,
        break_glass_justification: None,
        decided_at_ms: world.clock.1,
    };
    world.runtime.submit_bound_gate_decision(run, input)?;
    Ok(())
}

fn act_on_gates(world: &World, turn: usize) -> Check {
    use gate::GateDecision as D;
    match turn {
        1 => open_gate(world, 7),
        2 => decide(world, 7, D::Delegate, "approves"),
        3 => decide(world, 7, D::RequestMoreEvidence, "delegate"),
        4 => decide(world, 7, D::Approve, "delegate"),
        5 => open_gate(world, 8),
        6 => decide(world, 8, D::Approve, "approves"),
        _ => Ok(()),
    }
}

/// The question of the first attempt is never answered.
fn expire(world: &mut World) -> Check {
    world.clock.0 += PAUSE;
    world.clock.1 += u64::try_from(PAUSE.as_millis())?;
    timed(world.clock, || world.runtime.tick_all())?;
    Ok(())
}

/// An operator starts the failed run again.
fn start_again(world: &mut World) -> Check {
    let rows = world.db.events_for_run_full(RUN)?;
    let Some(J::RetryCheckpoint { payload, seq, .. }) = rows.last() else {
        return Err(format!("no checkpoint at the end: {:?}", rows.last()).into());
    };
    let checkpoint = crate::run_checkpoint::decode_checkpoint_payload(payload)?;
    let next = vb_storage::EventSeq::new(seq.get() + 1);
    timed(world.clock, || -> Check {
        world.runtime.recover_retry(RUN, checkpoint, next)?;
        world.runtime.tick_all()?;
        Ok(())
    })
}

/// One tick, and what the script has the world do before it.
fn scripted_turn(world: &mut World, plan: &CompiledWorkflow, case: Case, turn_no: usize) -> Check {
    let first = world.runtime.shards[0]
        .run_state_get(RUN)
        .is_none_or(|state| state.run_attempt.get() == 1);
    match case.script {
        Script::Gates => timed(world.clock, || act_on_gates(world, turn_no))?,
        Script::Cancel(at) if at == turn_no => world.runtime.cancel_run(RUN)?,
        Script::Kill(at) if at == turn_no => world.runtime.kill_run(RUN)?,
        Script::Retry if first => {
            let asked = world.runtime.shards[0].current_pending_ask_ticket(RUN);
            return if asked.is_some() {
                expire(world)
            } else {
                turn(world, plan, u16::MAX)
            };
        }
        _ => {}
    }
    turn(world, plan, case.failures)
}

/// Drives the run of a case to its end.
fn history(case: Case) -> Check<(World, CompiledWorkflow)> {
    history_seen(case, |_| ())
}

/// The same, and tells how many rows the run had written after each tick that left it alive.
fn history_seen(case: Case, mut paused: impl FnMut(usize)) -> Check<(World, CompiledWorkflow)> {
    let plan = load(case.hex)?;
    let mut live = submitted(&plan)?;
    let mut retried = case.script != Script::Retry;
    for turn_no in 0..TURNS {
        scripted_turn(&mut live, &plan, case, turn_no)
            .map_err(|error| format!("{} in turn {turn_no}: {error}", case.name))?;
        if live.runtime.shards[0].run_state_get(RUN).is_some() {
            paused(live.db.events_for_run_full(RUN)?.len());
            continue;
        }
        if retried {
            return Ok((live, plan));
        }
        start_again(&mut live)?;
        paused(live.db.events_for_run_full(RUN)?.len());
        retried = true;
    }
    Err("the run never ended".into())
}
