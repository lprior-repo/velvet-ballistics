use std::sync::Arc;

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use vb_core::action::{ActionTicket, RetryPolicy};
use vb_core::capability::CapabilitySet;
use vb_core::errors::{CoreError, InvariantKind};
use vb_core::frame::{RunFrame, StepState, is_valid_step_state_transition};
use vb_core::ids::{RunId, SlotIdx, StepIdx};
use vb_core::value::{SlotValue, Taint};
use vb_runtime::RuntimeError;
use vb_runtime::journal::{RuntimeJournalEvent, VolatileRuntimeJournal};
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::InspectResponse;

use super::common::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunLatticeState {
    Active,
    Completed,
    Cancelled,
    Killed,
}

impl RunLatticeState {
    const fn is_terminal(self) -> bool {
        !matches!(self, Self::Active)
    }

    const fn rank(self) -> u8 {
        match self {
            Self::Active => 0,
            Self::Completed | Self::Cancelled => 1,
            Self::Killed => 2,
        }
    }
}

struct LatticeRunTracker {
    run: RunId,
    state: RunLatticeState,
    last_ticket: Option<ActionTicket>,
}

fn master_step_state_transition_ok(current: StepState, target: StepState) -> bool {
    if current == target {
        return true;
    }
    match current {
        StepState::Pending => matches!(
            target,
            StepState::Running
                | StepState::Succeeded
                | StepState::Failed
                | StepState::Cancelled
                | StepState::Skipped
        ),
        StepState::Running => matches!(
            target,
            StepState::Succeeded
                | StepState::Failed
                | StepState::Waiting
                | StepState::Asking
                | StepState::Cancelled
                | StepState::Skipped
        ),
        StepState::Waiting | StepState::Asking => target == StepState::Running,
        StepState::Succeeded => target == StepState::Pending,
        StepState::Failed | StepState::Cancelled | StepState::Skipped => false,
        _ => false,
    }
}

fn verify_run_journal_lattice(
    events: &[RuntimeJournalEvent],
    tracker: &LatticeRunTracker,
    seed: u64,
    step: usize,
) -> SimResult<()> {
    let mut cancelled_count: usize = 0;
    let mut killed_count: usize = 0;
    let mut finished_count: usize = 0;

    for event in events {
        match event {
            RuntimeJournalEvent::RunCancelled { run, .. } if *run == tracker.run => {
                cancelled_count = cancelled_count.saturating_add(1);
            }
            RuntimeJournalEvent::RunKilled { run, .. } if *run == tracker.run => {
                killed_count = killed_count.saturating_add(1);
            }
            RuntimeJournalEvent::RunFinished { run, .. } if *run == tracker.run => {
                finished_count = finished_count.saturating_add(1);
            }
            _ => {}
        }
    }

    match tracker.state {
        RunLatticeState::Active => {
            ensure(
                cancelled_count == 0 && killed_count == 0 && finished_count == 0,
                format!(
                    "seed {seed} step {step}: active run has terminal journal events (c={cancelled_count}, k={killed_count}, f={finished_count})"
                ),
            )?;
        }
        RunLatticeState::Completed => {
            ensure(
                finished_count == 1 && cancelled_count == 0 && killed_count == 0,
                format!(
                    "seed {seed} step {step}: completed run regressed (c={cancelled_count}, k={killed_count}, f={finished_count})"
                ),
            )?;
        }
        RunLatticeState::Cancelled => {
            ensure(
                cancelled_count == 1 && killed_count == 0 && finished_count == 0,
                format!(
                    "seed {seed} step {step}: cancelled run violated idempotence/exclusivity (c={cancelled_count}, k={killed_count}, f={finished_count})"
                ),
            )?;
        }
        RunLatticeState::Killed => {
            ensure(
                killed_count == 1 && cancelled_count == 0 && finished_count == 0,
                format!(
                    "seed {seed} step {step}: killed run was downgraded or duplicated (c={cancelled_count}, k={killed_count}, f={finished_count})"
                ),
            )?;
        }
    }
    Ok(())
}

fn check_retired_ingress(
    runtime: &mut Runtime,
    result: vb_runtime::RuntimeResult<()>,
) -> SimResult<()> {
    ensure(
        result == Err(RuntimeError::RunNotFound),
        format!("retired ingress: {result:?}"),
    )?;
    let status = runtime
        .shard_status(0)
        .map_err(|e| format!("shard status: {e:?}"))?;
    ensure(
        status.command_queue_depth == 0,
        "retired result was queued".into(),
    )?;
    tick_ok(runtime, "idle tick after retired result")
}

// Retirement is already queued but the action is still live at ingress.
fn tick_retirement(
    runtime: &mut Runtime,
    tracker: &LatticeRunTracker,
    journal: &VolatileRuntimeJournal,
) -> SimResult<()> {
    if tracker.state.is_terminal() {
        return tick_ok(runtime, "repeated retirement");
    }
    let ticket = tracker.last_ticket.ok_or("active run missing ticket")?;
    runtime
        .fail_action(
            ticket,
            make_failure(RetryPolicy::NonRetryable, Taint::Clean),
        )
        .map_err(|e| format!("live failure rejected: {e:?}"))?;
    runtime
        .complete_action_with_output(
            ticket,
            make_action_output(SlotValue::I64(55), Taint::Clean)?,
        )
        .map_err(|e| format!("live completion rejected: {e:?}"))?;
    tick_ok(runtime, "retirement before queued results")?;
    let retired = journal
        .snapshot()
        .map_err(|e| format!("retirement snapshot: {e:?}"))?;
    for expected in [
        RuntimeError::InvalidActionCompletion,
        RuntimeError::RunNotFound,
    ] {
        let result = runtime.tick_all();
        ensure(
            result == Err(expected),
            format!("unexpected queued result: {result:?}"),
        )?;
        let after = journal
            .snapshot()
            .map_err(|e| format!("result snapshot: {e:?}"))?;
        ensure(
            after == retired,
            "queued result changed retired journal".into(),
        )?;
    }
    Ok(())
}

#[test]
fn vopr_cancel_kill_lattice_monotonicity_simulation() -> SimResult<()> {
    let contract = make_action_contract()?;

    for seed in 0..SEED_COUNT {
        let mut rng = StdRng::seed_from_u64(seed);
        let journal = Arc::new(VolatileRuntimeJournal::new());
        let mut runtime = Runtime::new(sim_shard_count()?, sim_shard_config(), journal.clone())
            .map_err(|err| format!("seed {seed}: runtime construction failed: {err:?}"))?;

        let run_count: usize = rng.random_range(1..=3);
        let mut trackers: Vec<LatticeRunTracker> = Vec::with_capacity(run_count);
        let base_run_id = seed
            .checked_mul(16)
            .and_then(|v| v.checked_add(100_000))
            .ok_or("run id overflow")?;

        for idx in 0..run_count {
            let run_offset = u64::try_from(idx).map_err(|_| "run offset conversion failed")?;
            let run = RunId::new(
                base_run_id
                    .checked_add(run_offset)
                    .ok_or("run id addition overflow")?,
            );
            let digest_byte = u8::try_from(seed & 0x7F)
                .unwrap_or(1)
                .saturating_add(u8::try_from(idx).unwrap_or(0));

            let immediate_finish = rng.random_range(0..4u8) == 0;
            if immediate_finish {
                let wf = make_immediate_finish_workflow(digest_byte)?;
                runtime
                    .submit_direct(run, wf)
                    .map_err(|err| format!("seed {seed}: submit_direct failed: {err:?}"))?;
                tick_ok(&mut runtime, "immediate finish tick")?;
                trackers.push(LatticeRunTracker {
                    run,
                    state: RunLatticeState::Completed,
                    last_ticket: None,
                });
            } else {
                let wf = make_retryable_action_workflow(digest_byte, 1)?;
                runtime
                    .submit_direct_with_inputs_grants_and_contracts(
                        run,
                        wf,
                        Box::from([(SlotIdx::ZERO, SlotValue::I64(1))]),
                        CapabilitySet::empty(),
                        Box::from([contract.clone()]),
                    )
                    .map_err(|err| format!("seed {seed}: submit action wf failed: {err:?}"))?;
                tick_ok(&mut runtime, "action suspend tick")?;
                let ticket = runtime
                    .lookup_pending_action_ticket(run, 0)
                    .ok_or_else(|| format!("seed {seed}: expected pending ticket for {run:?}"))?;
                trackers.push(LatticeRunTracker {
                    run,
                    state: RunLatticeState::Active,
                    last_ticket: Some(ticket),
                });
            }
        }

        let ops: usize = rng.random_range(6..=12);
        for step in 0..ops {
            let pick = rng.random_range(0..trackers.len());
            let Some(tracker) = trackers.get_mut(pick) else {
                return Err(format!("seed {seed}: tracker index out of bounds").into());
            };

            let prev_state = tracker.state;
            let counters_before = runtime.counters_snapshot();
            let journal_before = journal
                .snapshot()
                .map_err(|err| format!("seed {seed}: journal snapshot failed: {err:?}"))?;

            let action_kind: u8 = rng.random_range(0..5);
            match action_kind {
                0 => {
                    runtime.cancel_run(tracker.run).map_err(|err| {
                        format!("seed {seed} step {step}: cancel_run failed: {err:?}")
                    })?;
                    tick_retirement(&mut runtime, tracker, &journal)?;

                    if prev_state == RunLatticeState::Active {
                        tracker.state = RunLatticeState::Cancelled;
                        let counters_after = runtime.counters_snapshot();
                        ensure(
                            counters_after.runs_failed
                                == counters_before.runs_failed.saturating_add(1),
                            format!(
                                "seed {seed} step {step}: cancel_run did not increment runs_failed"
                            ),
                        )?;
                    } else {
                        let counters_after = runtime.counters_snapshot();
                        let journal_after = journal.snapshot().map_err(|err| {
                            format!("seed {seed}: journal snapshot failed: {err:?}")
                        })?;
                        ensure(
                            counters_before.runs_failed == counters_after.runs_failed
                                && counters_before.runs_completed == counters_after.runs_completed,
                            format!(
                                "seed {seed} step {step}: cancel on terminal {prev_state:?} mutated counters"
                            ),
                        )?;
                        ensure(
                            journal_before == journal_after,
                            format!(
                                "seed {seed} step {step}: cancel on terminal {prev_state:?} mutated journal"
                            ),
                        )?;
                    }
                }
                1 => {
                    runtime.kill_run(tracker.run).map_err(|err| {
                        format!("seed {seed} step {step}: kill_run failed: {err:?}")
                    })?;
                    tick_retirement(&mut runtime, tracker, &journal)?;

                    if prev_state == RunLatticeState::Active {
                        tracker.state = RunLatticeState::Killed;
                        let counters_after = runtime.counters_snapshot();
                        ensure(
                            counters_after.runs_failed
                                == counters_before.runs_failed.saturating_add(1),
                            format!(
                                "seed {seed} step {step}: kill_run did not increment runs_failed"
                            ),
                        )?;
                    } else {
                        let counters_after = runtime.counters_snapshot();
                        let journal_after = journal.snapshot().map_err(|err| {
                            format!("seed {seed}: journal snapshot failed: {err:?}")
                        })?;
                        ensure(
                            counters_before.runs_failed == counters_after.runs_failed
                                && counters_before.runs_completed == counters_after.runs_completed,
                            format!(
                                "seed {seed} step {step}: kill on terminal {prev_state:?} mutated counters"
                            ),
                        )?;
                        ensure(
                            journal_before == journal_after,
                            format!(
                                "seed {seed} step {step}: kill on terminal {prev_state:?} mutated journal"
                            ),
                        )?;
                    }
                }
                2 => {
                    if let Some(ticket) = tracker.last_ticket {
                        let out = make_action_output(SlotValue::I64(55), Taint::Clean)?;
                        let result = runtime.complete_action_with_output(ticket, out);
                        if prev_state == RunLatticeState::Active {
                            result.map_err(|err| {
                                format!(
                                    "seed {seed} step {step}: live completion rejected: {err:?}"
                                )
                            })?;
                            tick_ok(&mut runtime, "complete active action tick")?;
                            tracker.state = RunLatticeState::Completed;
                            let counters_after = runtime.counters_snapshot();
                            ensure(
                                counters_after.runs_completed
                                    == counters_before.runs_completed.saturating_add(1),
                                format!(
                                    "seed {seed} step {step}: completion did not increment runs_completed"
                                ),
                            )?;
                        } else {
                            check_retired_ingress(&mut runtime, result)?;
                            let journal_after = journal
                                .snapshot()
                                .map_err(|err| format!("seed {seed}: snapshot failed: {err:?}"))?;
                            ensure(
                                journal_before == journal_after,
                                format!(
                                    "seed {seed} step {step}: completion on terminal {prev_state:?} mutated journal"
                                ),
                            )?;
                        }
                    }
                }
                3 => {
                    if prev_state.is_terminal()
                        && let Some(ticket) = tracker.last_ticket
                    {
                        let result = runtime.fail_action(
                            ticket,
                            make_failure(RetryPolicy::NonRetryable, Taint::Clean),
                        );
                        check_retired_ingress(&mut runtime, result)?;
                        let journal_after = journal
                            .snapshot()
                            .map_err(|err| format!("seed {seed}: snapshot failed: {err:?}"))?;
                        ensure(
                            journal_before == journal_after,
                            format!(
                                "seed {seed} step {step}: fail_action on terminal {prev_state:?} mutated journal"
                            ),
                        )?;
                    }
                }
                _ => {
                    tick_ok(&mut runtime, "idle tick")?;
                    if prev_state.is_terminal() {
                        let inspect = runtime
                            .snapshot_run(tracker.run, u64::try_from(step).unwrap_or(0))
                            .map_err(|err| {
                                format!("seed {seed} step {step}: snapshot_run failed: {err:?}")
                            })?;
                        ensure(
                            matches!(inspect, InspectResponse::NotFound { run, .. } if run == tracker.run),
                            format!(
                                "seed {seed} step {step}: terminal run {prev_state:?} returned unexpected inspect {inspect:?}"
                            ),
                        )?;
                    }
                }
            }

            ensure(
                tracker.state.rank() >= prev_state.rank(),
                format!(
                    "seed {seed} step {step}: lattice rank regressed from {prev_state:?} to {:?}",
                    tracker.state
                ),
            )?;
            if prev_state == RunLatticeState::Killed {
                ensure(
                    tracker.state == RunLatticeState::Killed,
                    format!(
                        "seed {seed} step {step}: Killed downgraded to {:?}",
                        tracker.state
                    ),
                )?;
            }
            if tracker.state.is_terminal() {
                ensure(
                    runtime
                        .lookup_pending_action_ticket(tracker.run, 0)
                        .is_none(),
                    format!(
                        "seed {seed} step {step}: terminal run {:?} retained pending action ticket",
                        tracker.state
                    ),
                )?;
            }

            let events = journal
                .snapshot()
                .map_err(|err| format!("seed {seed}: journal snapshot failed: {err:?}"))?;
            verify_run_journal_lattice(&events, tracker, seed, step)?;
        }

        let step_count: u16 = rng.random_range(2..=6);
        let mut frame = RunFrame::new(
            RunId::new(seed.saturating_add(1)),
            StepIdx::ZERO,
            step_count,
            2,
        )
        .map_err(|err| format!("seed {seed}: RunFrame::new failed: {err:?}"))?;

        for _ in 0..24 {
            let step_raw: u16 = rng.random_range(0..step_count);
            let step_idx = StepIdx::new(step_raw);
            let prev = frame
                .step_state(step_idx)
                .map_err(|err| format!("seed {seed}: step_state read failed: {err:?}"))?;
            let target = pick_step_state(&mut rng)?;

            let predicate_ok = is_valid_step_state_transition(prev, target);
            let master_ok = master_step_state_transition_ok(prev, target);
            ensure(
                predicate_ok == master_ok,
                format!(
                    "seed {seed}: is_valid_step_state_transition({prev:?}, {target:?}) = {predicate_ok} disagrees with MASTER §45 table ({master_ok})"
                ),
            )?;

            let res = apply_frame_step_state(&mut frame, step_idx, target);
            ensure(
                res.is_ok() == predicate_ok,
                format!(
                    "seed {seed}: RunFrame transition {prev:?} -> {target:?} disagreed with predicate ({res:?} vs {predicate_ok})"
                ),
            )?;

            let after = frame
                .step_state(step_idx)
                .map_err(|err| format!("seed {seed}: step_state read after transition: {err:?}"))?;

            match res {
                Ok(()) => {
                    ensure(
                        after == target,
                        format!(
                            "seed {seed}: accepted transition {prev:?} -> {target:?} left frame state at {after:?}"
                        ),
                    )?;
                }
                Err(err) => {
                    ensure(
                        matches!(
                            &err,
                            CoreError::InternalInvariantViolation {
                                reason: InvariantKind::InvalidStateTransition
                            }
                        ),
                        format!(
                            "seed {seed}: rejected transition {prev:?} -> {target:?} returned {err:?}, expected InternalInvariantViolation {{ reason: InvalidStateTransition }}"
                        ),
                    )?;
                    ensure(
                        after == prev,
                        format!(
                            "seed {seed}: rejected transition {prev:?} -> {target:?} mutated frame state to {after:?}"
                        ),
                    )?;
                }
            }

            if matches!(
                prev,
                StepState::Cancelled | StepState::Failed | StepState::Skipped
            ) {
                ensure(
                    after == prev,
                    format!("seed {seed}: terminal StepState {prev:?} escaped to {after:?}"),
                )?;
                if target == prev {
                    ensure(
                        predicate_ok,
                        format!(
                            "seed {seed}: terminal StepState {prev:?} self-transition must be idempotent"
                        ),
                    )?;
                } else {
                    ensure(
                        !predicate_ok,
                        format!(
                            "seed {seed}: terminal StepState {prev:?} accepted transition to {target:?}"
                        ),
                    )?;
                }
            }
        }
    }

    Ok(())
}
