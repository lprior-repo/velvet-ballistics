const GATE_LIFECYCLE_FIXTURE: &str = include_str!("../../tests/fixtures/gate_lifecycle.txt");

#[derive(Debug, Clone, PartialEq, Eq)]
struct GateLifecycleRow {
    case_id: String,
    pc: usize,
    op: String,
    phase: String,
    kind: String,
    delegated: bool,
    binding_ok: bool,
    decision: String,
    writes: String,
    now: u64,
    result: String,
    durability: String,
    callbacks: String,
    next_phase: String,
    next_kind: String,
    next_delegated: bool,
    next_binding_ok: bool,
    next_decision: String,
    next_writes: String,
    next_now: u64,
    next_result: String,
    next_callbacks: String,
    limited: bool,
    refuse: bool,
    next_limited: bool,
    next_refuse: bool,
}

#[path = "gate_lifecycle_model/history.rs"]
mod history;
#[path = "gate_lifecycle_model/journal.rs"]
mod journal;
use journal::GateLifecycleJournal;

fn parse_gate_lifecycle_fixture(text: &str) -> Result<Vec<GateLifecycleRow>, String> {
    let mut rows = Vec::new();
    for (line_number, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('|').collect();
        if fields.len() != 26 {
            return Err(format!(
                "line {} has {} fields",
                line_number + 1,
                fields.len()
            ));
        }
        let boolean = |field: &str| match field {
            "0" => Ok(false),
            "1" => Ok(true),
            _ => Err(format!("invalid boolean {field:?}")),
        };
        let usize_field = |field: &str| field.parse::<usize>().map_err(|error| error.to_string());
        let u64_field = |field: &str| field.parse::<u64>().map_err(|error| error.to_string());
        rows.push(GateLifecycleRow {
            case_id: fields[0].to_owned(),
            pc: usize_field(fields[1])?,
            op: fields[2].to_owned(),
            phase: fields[3].to_owned(),
            kind: fields[4].to_owned(),
            delegated: boolean(fields[5])?,
            binding_ok: boolean(fields[6])?,
            decision: fields[7].to_owned(),
            writes: fields[8].to_owned(),
            now: u64_field(fields[9])?,
            result: fields[10].to_owned(),
            durability: fields[11].to_owned(),
            callbacks: fields[12].to_owned(),
            next_phase: fields[13].to_owned(),
            next_kind: fields[14].to_owned(),
            next_delegated: boolean(fields[15])?,
            next_binding_ok: boolean(fields[16])?,
            next_decision: fields[17].to_owned(),
            next_writes: fields[18].to_owned(),
            next_now: u64_field(fields[19])?,
            next_result: fields[20].to_owned(),
            next_callbacks: fields[21].to_owned(),
            limited: boolean(fields[22])?,
            refuse: boolean(fields[23])?,
            next_limited: boolean(fields[24])?,
            next_refuse: boolean(fields[25])?,
        });
    }
    if rows.is_empty() {
        return Err("fixture contains no gate transitions".to_owned());
    }
    rows.sort_by(|left, right| {
        left.case_id
            .cmp(&right.case_id)
            .then(left.pc.cmp(&right.pc))
    });
    Ok(rows)
}

struct GateReplay {
    run: RunId,
    runtime: Runtime,
    journal: Arc<GateLifecycleJournal>,
    bound: BoundManualGate,
    legacy: ManualGate,
    open: bool,
    kind: &'static str,
    delegated: bool,
    binding_ok: bool,
    decision: &'static str,
    now: u64,
    last_result: &'static str,
}

fn make_gate_replay(case_id: &str) -> Result<GateReplay, proptest::test_runner::TestCaseError> {
    let run = RunId::new(
        94600
            + case_id
                .bytes()
                .fold(0_u64, |sum, byte| sum.wrapping_add(u64::from(byte)))
                % 300,
    );
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(500);
    let shard_count = NonZeroUsize::new(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("one shard"))?;
    let journal = GateLifecycleJournal::shared();
    let mut runtime = Runtime::new(shard_count, runtime_config(), journal.clone())?;
    let workflow = gate_chain_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("gate workflow"))?;
    proptest::prop_assert_eq!(runtime.submit_compiled(run, workflow), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let policy_digest = WorkflowDigest::from_bytes([5; 32]);
    let shard = runtime
        .shards
        .first_mut()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("one shard"))?;
    let state = shard
        .run_state_get_mut(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("submitted run"))?;
    let admission = state
        .admission
        .take()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("admission"))?;
    state.admission =
        Some(admission.with_policy_pin(vb_storage::RunPolicyPin::Pinned(policy_digest)));
    let legacy = gate_fixture(run, 7)?;
    let bound = bound_gate_fixture(&runtime, run, 7)?;
    Ok(GateReplay {
        run,
        runtime,
        journal,
        bound,
        legacy,
        open: false,
        kind: "None",
        delegated: false,
        binding_ok: true,
        decision: "None",
        now: 500,
        last_result: "Init",
    })
}

fn phase(replay: &GateReplay) -> Result<&'static str, String> {
    let shard = replay
        .runtime
        .shards
        .first()
        .ok_or_else(|| "missing shard".to_owned())?;
    if shard.terminal_runs_contains(replay.run) {
        return Ok("Failed");
    }
    match shard.runtime_state_get(replay.run) {
        Some(RuntimeState::Running) => Ok("Running"),
        Some(RuntimeState::Resumable) => Ok("Resumable"),
        Some(state) => Err(format!("unmodeled runtime state {state:?}")),
        None if !shard.run_state_contains(replay.run) => Ok("Missing"),
        None => Err("run state missing".to_owned()),
    }
}

fn writes(replay: &GateReplay) -> Result<String, String> {
    replay
        .journal
        .write_projection()
        .map_err(|error| format!("journal: {error:?}"))
}

fn callbacks(replay: &GateReplay) -> Result<String, String> {
    replay
        .journal
        .callback_projection()
        .map_err(|error| format!("journal: {error:?}"))
}

fn kind(replay: &GateReplay) -> &'static str {
    if replay.open { replay.kind } else { "None" }
}

fn observed_gate_kind(replay: &GateReplay) -> Result<&'static str, String> {
    let shard = replay
        .runtime
        .shards
        .first()
        .ok_or_else(|| "missing shard".to_owned())?;
    if shard
        .open_gates
        .values()
        .any(|open| open.gate.run == replay.run)
    {
        Ok("Legacy")
    } else if shard
        .bound_open_gates
        .values()
        .any(|open| open.gate.gate.run == replay.run)
    {
        Ok("Bound")
    } else {
        Ok("None")
    }
}

fn observed_delegated(replay: &GateReplay) -> Result<bool, String> {
    let shard = replay
        .runtime
        .shards
        .first()
        .ok_or_else(|| "missing shard".to_owned())?;
    Ok(shard
        .open_gates
        .values()
        .any(|open| open.gate.run == replay.run && open.delegated_to.is_some())
        || shard
            .bound_open_gates
            .values()
            .any(|open| open.gate.gate.run == replay.run && open.delegated_to.is_some()))
}

fn binding_ok(replay: &GateReplay) -> Result<bool, String> {
    let shard = replay
        .runtime
        .shards
        .first()
        .ok_or_else(|| "missing shard".to_owned())?;
    let Some(state) = shard.run_state_get(replay.run) else {
        return Ok(replay.binding_ok);
    };
    let Some(admission) = state.admission.as_ref() else {
        return Ok(false);
    };
    Ok(
        matches!(admission.policy_pin(), vb_storage::RunPolicyPin::Pinned(digest) if digest.as_bytes() == [5; 32]),
    )
}

fn assert_gate_row_state(replay: &GateReplay, row: &GateLifecycleRow) -> Result<(), String> {
    let shard = replay
        .runtime
        .shards
        .first()
        .ok_or_else(|| "missing shard".to_owned())?;
    let plan = *replay
        .journal
        .fallback_seq
        .lock()
        .map_err(|_| "poisoned fallback plan")?;
    if plan.is_some() != row.limited || plan.is_some_and(|(_, refuse)| refuse) != row.refuse {
        return Err(format!(
            "{}:{} unexpected failure-write plan {plan:?}",
            row.case_id, row.pc
        ));
    }
    let observed_gate = shard.open_gate_for(replay.run);
    let observed_open = observed_gate.is_some();
    let observed_binding = binding_ok(replay)?;
    let actual_kind = observed_gate_kind(replay)?;
    let actual_delegated = observed_delegated(replay)?;
    replay.journal.assert_run_events(replay.run, row.now)?;
    let durability = replay
        .journal
        .durability_profile()
        .map(|profile| format!("{profile:?}"))
        .unwrap_or_else(|| "None".to_owned());
    if shard.checked_out_run_contains(replay.run)
        || phase(replay)? != row.phase
        || kind(replay) != row.kind
        || actual_kind != row.kind
        || observed_open != replay.open
        || observed_gate.map(vb_core::manual_gate::GateId::get) != row.kind.ne("None").then_some(7)
        || replay.delegated != row.delegated
        || actual_delegated != row.delegated
        || observed_binding != row.binding_ok
        || replay.decision != row.decision
        || writes(replay)? != row.writes
        || replay.now != row.now
        || replay.last_result != row.result
        || durability != row.durability
        || callbacks(replay)? != row.callbacks
    {
        return Err(format!(
            "{}:{} pre-state mismatch: phase={}, kind={}, gate={observed_gate:?}, delegated={}, binding={observed_binding}, decision={}, writes={}, clock={}, result={}, durability={}, callbacks={}",
            row.case_id,
            row.pc,
            phase(replay)?,
            kind(replay),
            replay.delegated,
            replay.decision,
            writes(replay)?,
            replay.now,
            replay.last_result,
            durability,
            callbacks(replay)?
        ));
    }
    Ok(())
}

fn expected_steps(case_id: &str) -> Option<usize> {
    match case_id {
        "bound_approve_budget" => Some(5),
        "legacy_orphan" | "bound_orphan" => Some(4),
        "legacy_duplicate" | "bound_duplicate" => Some(3),
        "legacy_approve"
        | "legacy_deny"
        | "legacy_more"
        | "legacy_break"
        | "legacy_bound_decision"
        | "bound_approve"
        | "bound_deny"
        | "bound_break"
        | "bound_legacy_decision"
        | "bound_expired_decision"
        | "bound_exact_deadline" => Some(2),
        "legacy_deny_atomic" | "legacy_timeout" | "bound_deny_atomic" | "bound_stale"
        | "bound_timeout" => Some(3),
        "legacy_deny_budget"
        | "legacy_timeout_budget"
        | "bound_deny_budget"
        | "bound_timeout_budget" => Some(4),
        "legacy_delegate"
        | "legacy_timeout_atomic"
        | "bound_more"
        | "bound_delegate"
        | "bound_timeout_atomic" => Some(4),
        _ => None,
    }
}

fn effective_clock(op: &str) -> u64 {
    match op {
        "OpenLegacy" | "OpenBound" => 500,
        "TimeoutAtDeadline" => 1500,
        "Timeout" | "TimeoutRefused" | "ExpiredApprove" => 1501,
        "ExactApprove" => 1500,
        _ => 600,
    }
}

fn input_for(choice: GateDecision, at: u64, approver: &str) -> Result<GateDecisionInput, String> {
    let mut input =
        gate_input_fixture(7, choice).map_err(|error| format!("input fixture: {error}"))?;
    input.approver = gate_person(approver).map_err(|error| format!("approver: {error}"))?;
    input.decided_at_ms = at;
    if choice == GateDecision::Delegate {
        input.delegated_to =
            Some(gate_person("carol").map_err(|error| format!("delegate: {error}"))?);
    }
    if choice == GateDecision::BreakGlass {
        input.break_glass_justification = Some("emergency override".to_owned());
    }
    Ok(input)
}

fn enqueue_and_tick(
    replay: &mut GateReplay,
    command: crate::shard::ShardCommand,
) -> crate::RuntimeResult<()> {
    replay
        .runtime
        .shards
        .first()
        .ok_or(RuntimeError::RunNotFound)?
        .enqueue(command)?;
    replay.runtime.tick_all().map(|_| ())
}

fn result_name(result: &crate::RuntimeResult<()>) -> Result<&'static str, String> {
    match result {
        Ok(()) => Ok("Ok"),
        Err(RuntimeError::JournalFull { .. }) => Ok("JournalFull"),
        Err(RuntimeError::GateJournalBudgetExceeded { gate }) if *gate == GateId::new(7) => {
            Ok("GateJournalBudgetExceeded")
        }
        Err(RuntimeError::GateWrongDelegate { .. }) => Ok("GateWrongDelegate"),
        Err(RuntimeError::GateNotOpen { gate }) if *gate == GateId::new(7) => Ok("GateNotOpen"),
        Err(RuntimeError::GateAlreadyOpen { gate }) if *gate == GateId::new(7) => {
            Ok("GateAlreadyOpen")
        }
        Err(RuntimeError::RunNotFound) => Ok("RunNotFound"),
        Err(RuntimeError::GateEvaluationFailed { source }) => match source {
            crate::manual_gate::GateError::NotTimedOut => Ok("NotTimedOut"),
            crate::manual_gate::GateError::DecisionAfterTimeout { .. } => {
                Ok("DecisionAfterTimeout")
            }
            crate::manual_gate::GateError::LegacyGateWithoutBinding { .. } => {
                Ok("LegacyGateWithoutBinding")
            }
            crate::manual_gate::GateError::BoundGateRequired { .. } => Ok("BoundGateRequired"),
            crate::manual_gate::GateError::BoundGateBindingMismatch { .. } => {
                Ok("BoundGateBindingMismatch")
            }
            other => Err(format!("unmodeled gate refusal {other:?}")),
        },
        Err(other) => Err(format!("unmodeled runtime refusal {other:?}")),
    }
}

fn latest_outcome(replay: &GateReplay, bound: bool) -> Result<GateOutcome, String> {
    if bound {
        replay
            .journal
            .bound_decisions()
            .map_err(|error| format!("bound decisions: {error:?}"))?
            .last()
            .map(|record| record.record.outcome)
            .ok_or_else(|| "missing bound decision".to_owned())
    } else {
        replay
            .journal
            .legacy_decisions()
            .map_err(|error| format!("legacy decisions: {error:?}"))?
            .last()
            .map(|record| record.outcome)
            .ok_or_else(|| "missing legacy decision".to_owned())
    }
}

fn latest_delegated(replay: &GateReplay, bound: bool) -> Result<bool, String> {
    if bound {
        replay
            .journal
            .bound_decisions()
            .map_err(|error| format!("bound decisions: {error:?}"))?
            .last()
            .map(|record| record.record.delegated_to.is_some())
            .ok_or_else(|| "missing bound decision".to_owned())
    } else {
        replay
            .journal
            .legacy_decisions()
            .map_err(|error| format!("legacy decisions: {error:?}"))?
            .last()
            .map(|record| record.delegated_to.is_some())
            .ok_or_else(|| "missing legacy decision".to_owned())
    }
}

fn outcome_name(outcome: GateOutcome) -> &'static str {
    match outcome {
        GateOutcome::Approved => "Approved",
        GateOutcome::BreakGlassApproved => "BreakGlassApproved",
        GateOutcome::Denied => "Denied",
        GateOutcome::Delegated => "Delegated",
        GateOutcome::MoreEvidenceRequested => "MoreEvidence",
        GateOutcome::Escalated => "Escalated",
    }
}

fn limit_to_failure(replay: &mut GateReplay) -> Result<(), String> {
    let run = replay.run;
    let shard = replay.runtime.shards.first_mut().ok_or("missing shard")?;
    let attempt = shard
        .run_state_get(run)
        .ok_or("missing gate run")?
        .run_attempt
        .get();
    let bytes = shard
        .journal_event_bytes(&RuntimeJournalEvent::RunFailed { run, attempt })
        .map_err(|error| format!("failure charge: {error:?}"))?;
    let seq = shard.journal_sequence_for(run);
    let state = shard.run_state_get_mut(run).ok_or("missing gate run")?;
    let admission = state.admission.take().ok_or("missing gate admission")?;
    let mut budget = admission.budget().ok_or("missing gate budget")?;
    budget.max_journal_bytes_total = state
        .journal_bytes_written
        .checked_add(bytes)
        .ok_or("gate budget overflow")?;
    state.admission = Some(admission.with_attached_budget(budget));
    *replay
        .journal
        .fallback_seq
        .lock()
        .map_err(|_| "poisoned fallback plan")? = Some((seq, true));
    Ok(())
}

fn execute_operation(
    replay: &mut GateReplay,
    row: &GateLifecycleRow,
    clock: u64,
) -> Result<&'static str, String> {
    let before_state = replay
        .runtime
        .shards
        .first()
        .and_then(|shard| shard.run_state_get(replay.run))
        .cloned();
    let before_writes = replay
        .journal
        .ordered_writes()
        .map_err(|error| format!("journal: {error:?}"))?;
    let before_open = replay
        .runtime
        .shards
        .first()
        .and_then(|shard| shard.open_gate_for(replay.run));
    let before_queue = replay
        .runtime
        .shards
        .first()
        .ok_or_else(|| "missing shard".to_owned())?
        .command_queue_len();
    let bound = match row.op.as_str() {
        "BoundApprove" | "OpenBound" => true,
        "LegacyApprove" => false,
        "Approve" if row.case_id == "bound_orphan" => true,
        _ => observed_gate_kind(replay)? == "Bound",
    };
    if matches!(row.op.as_str(), "DenyRefused" | "TimeoutRefused") {
        replay
            .journal
            .fail_next_failing_pair
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }
    let op_result = match row.op.as_str() {
        "OpenLegacy" => {
            let command = crate::shard::ShardCommand::OpenGate {
                gate: replay.legacy.clone(),
                opened_at_ms: 500,
                requester: gate_person("bob").map_err(|error| format!("requester: {error}"))?,
            };
            enqueue_and_tick(replay, command)
        }
        "OpenBound" => {
            let command = crate::shard::ShardCommand::OpenBoundGate {
                gate: replay.bound.clone(),
                opened_at_ms: 500,
                requester: gate_person("bob").map_err(|error| format!("requester: {error}"))?,
            };
            enqueue_and_tick(replay, command)
        }
        "DetachRun" => {
            replay
                .runtime
                .shards
                .first_mut()
                .ok_or("missing shard")?
                .run_state_remove(replay.run)
                .ok_or("missing gate owner")?;
            Ok(())
        }
        "LimitToFailure" => {
            limit_to_failure(replay)?;
            Ok(())
        }
        "StaleBinding" => {
            let shard = replay
                .runtime
                .shards
                .first_mut()
                .ok_or_else(|| "missing shard".to_owned())?;
            let state = shard
                .run_state_get_mut(replay.run)
                .ok_or_else(|| "missing run state".to_owned())?;
            let admission = state
                .admission
                .take()
                .ok_or_else(|| "missing admission".to_owned())?;
            state.admission = Some(admission.with_policy_pin(vb_storage::RunPolicyPin::Pinned(
                WorkflowDigest::from_bytes([9; 32]),
            )));
            replay.binding_ok = false;
            Ok(())
        }
        "BoundApprove" | "LegacyApprove" | "WrongDelegate" | "ExpiredApprove" | "Approve"
        | "ExactApprove" | "DelegateApprove" | "Deny" | "DenyRefused" | "MoreEvidence"
        | "Delegate" | "BreakGlass" => {
            let choice = match row.op.as_str() {
                "Approve" | "ExactApprove" | "DelegateApprove" | "BoundApprove"
                | "LegacyApprove" | "WrongDelegate" | "ExpiredApprove" => GateDecision::Approve,
                "Deny" | "DenyRefused" => GateDecision::Deny,
                "MoreEvidence" => GateDecision::RequestMoreEvidence,
                "Delegate" => GateDecision::Delegate,
                _ => GateDecision::BreakGlass,
            };
            let approver = if row.op == "DelegateApprove" {
                "carol"
            } else {
                "alice"
            };
            let input = input_for(choice, clock, approver)?;
            let command = if bound {
                crate::shard::ShardCommand::SubmitBoundGateDecision {
                    run: replay.run,
                    input,
                    operator_trust: OperatorTrust::InProcessCaller,
                }
            } else {
                crate::shard::ShardCommand::SubmitGateDecision {
                    run: replay.run,
                    input,
                }
            };
            enqueue_and_tick(replay, command)
        }
        "Timeout" | "TimeoutAtDeadline" | "TimeoutRefused" => {
            let command = if bound {
                crate::shard::ShardCommand::EscalateBoundGate {
                    run: replay.run,
                    gate: GateId::new(7),
                    now_ms: clock,
                }
            } else {
                crate::shard::ShardCommand::EscalateGate {
                    run: replay.run,
                    gate: GateId::new(7),
                    now_ms: clock,
                }
            };
            enqueue_and_tick(replay, command)
        }
        other => return Err(format!("unknown operation {other}")),
    };
    let result_name = result_name(&op_result)?;
    let after_queue = replay
        .runtime
        .shards
        .first()
        .ok_or_else(|| "missing shard".to_owned())?
        .command_queue_len();
    if after_queue != before_queue {
        return Err(format!(
            "{} did not consume exactly its queued command",
            row.op
        ));
    }
    if matches!(result_name, "RunNotFound" | "GateNotOpen") && before_state.is_none() {
        let shard = replay.runtime.shards.first().ok_or("missing shard")?;
        if shard.run_state_contains(replay.run)
            || shard.open_gate_for(replay.run).is_some()
            || replay
                .journal
                .ordered_writes()
                .map_err(|e| format!("journal: {e:?}"))?
                != before_writes
        {
            return Err("orphan cleanup changed writes or retained the gate".into());
        }
        replay.decision = "Retired";
        replay.open = false;
        replay.kind = "None";
    } else if result_name == "GateJournalBudgetExceeded"
        && matches!(row.op.as_str(), "Deny" | "Timeout")
    {
        let shard = replay.runtime.shards.first().ok_or("missing shard")?;
        if shard.run_state_contains(replay.run)
            || shard.checked_out_run_contains(replay.run)
            || !shard.terminal_runs_contains(replay.run)
            || shard.counters().snapshot().runs_failed != 1
        {
            return Err("budget failure did not retire the run exactly once".into());
        }
        replay.decision = "BudgetExceeded";
        replay.open = false;
        replay.kind = "None";
        replay.delegated = false;
    } else if op_result.is_err() {
        let callbacks_after = replay
            .journal
            .callback_projection()
            .map_err(|error| format!("journal: {error:?}"))?;
        let atomic_refusal = matches!(row.op.as_str(), "DenyRefused" | "TimeoutRefused");
        if atomic_refusal && !callbacks_after.ends_with('P') {
            return Err(format!(
                "{} did not invoke its atomic pair callback",
                row.op
            ));
        }
        let after_state = replay
            .runtime
            .shards
            .first()
            .and_then(|shard| shard.run_state_get(replay.run))
            .cloned();
        let after_writes = replay
            .journal
            .ordered_writes()
            .map_err(|error| format!("journal: {error:?}"))?;
        let after_open = replay
            .runtime
            .shards
            .first()
            .and_then(|shard| shard.open_gate_for(replay.run));
        let after_queue = replay
            .runtime
            .shards
            .first()
            .ok_or_else(|| "missing shard".to_owned())?
            .command_queue_len();
        if after_state != before_state
            || after_writes != before_writes
            || after_open != before_open
            || after_queue != before_queue
        {
            return Err(format!(
                "{} refusal changed state, gate or durable write order",
                row.op
            ));
        }
        replay.decision = "Refused";
    } else {
        match row.op.as_str() {
            "OpenLegacy" | "OpenBound" => {
                let opened = replay
                    .journal
                    .opened()
                    .map_err(|error| format!("open records: {error:?}"))?;
                replay.kind = match opened.last() {
                    Some(&"O") => "Legacy",
                    Some(&"B") => "Bound",
                    _ => return Err("open callback missing".to_owned()),
                };
                replay.open = true;
            }
            "StaleBinding" | "LimitToFailure" | "DetachRun" => {}
            "BoundApprove" | "LegacyApprove" | "WrongDelegate" | "ExpiredApprove"
            | "TimeoutAtDeadline" => {
                return Err(format!("{} unexpectedly succeeded", row.op));
            }
            "Approve" | "ExactApprove" | "DelegateApprove" | "Deny" | "MoreEvidence"
            | "Delegate" | "BreakGlass" => {
                replay.decision = outcome_name(latest_outcome(replay, bound)?);
                replay.delegated = latest_delegated(replay, bound)?;
                replay.open = matches!(row.op.as_str(), "MoreEvidence" | "Delegate");
                replay.kind = if replay.open {
                    if bound { "Bound" } else { "Legacy" }
                } else {
                    "None"
                };
                if !replay.open {
                    replay.delegated = false;
                }
            }
            "Timeout" => {
                if replay
                    .journal
                    .callback_calls()
                    .map_err(|error| format!("journal: {error:?}"))?
                    .last()
                    != Some(&"P")
                {
                    return Err("Timeout did not invoke its atomic pair callback".to_owned());
                }
                replay.decision = outcome_name(latest_outcome(replay, bound)?);
                replay.open = false;
                replay.kind = "None";
                replay.delegated = false;
            }
            _ => return Err(format!("{} unexpectedly succeeded", row.op)),
        }
    }
    replay.now = clock;
    replay.last_result = result_name;
    Ok(result_name)
}

#[test]
fn gate_lifecycle_model_replays_tlc_decisions() -> proptest::test_runner::TestCaseResult {
    let rows = parse_gate_lifecycle_fixture(GATE_LIFECYCLE_FIXTURE)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut case_ids = std::collections::BTreeSet::new();
    for row in &rows {
        case_ids.insert(row.case_id.as_str());
    }
    proptest::prop_assert_eq!(case_ids.len(), 30);
    for case_id in case_ids {
        let mut replay = make_gate_replay(case_id)?;
        let case_rows: Vec<&GateLifecycleRow> =
            rows.iter().filter(|row| row.case_id == case_id).collect();
        proptest::prop_assert_eq!(
            case_rows.len(),
            expected_steps(case_id).ok_or_else(|| {
                proptest::test_runner::TestCaseError::fail(format!("unknown TLA case {case_id}"))
            })?,
            "{} transition count",
            case_id
        );
        for (index, row) in case_rows.into_iter().enumerate() {
            proptest::prop_assert_eq!(row.pc, index + 1, "{}", row.case_id);
            let clock = effective_clock(&row.op);
            let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(clock);
            assert_gate_row_state(&replay, row)
                .map_err(proptest::test_runner::TestCaseError::fail)?;
            let ledger = history::Ledger::snapshot(&replay)?;
            let result = execute_operation(&mut replay, row, clock)
                .map_err(proptest::test_runner::TestCaseError::fail)?;
            proptest::prop_assert_eq!(
                result,
                row.next_result.as_str(),
                "{}:{} operation result",
                row.case_id,
                row.pc
            );
            let mut next = row.clone();
            next.phase.clone_from(&row.next_phase);
            next.kind.clone_from(&row.next_kind);
            next.delegated = row.next_delegated;
            next.binding_ok = row.next_binding_ok;
            next.decision.clone_from(&row.next_decision);
            next.writes.clone_from(&row.next_writes);
            next.now = row.next_now;
            next.result.clone_from(&row.next_result);
            next.callbacks.clone_from(&row.next_callbacks);
            next.limited = row.next_limited;
            next.refuse = row.next_refuse;
            ledger.check(&replay, row)?;
            assert_gate_row_state(&replay, &next)
                .map_err(proptest::test_runner::TestCaseError::fail)?;
        }
    }
    Ok(())
}
