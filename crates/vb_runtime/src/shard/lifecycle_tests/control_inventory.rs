use super::{
    RunId, RuntimeError, Shard, SlotIdx, SlotValue, require_workflow, small_config, submit_run,
    suspended_workflow,
};
use crate::shard::types::{RuntimeEvent, RuntimeState};
use std::collections::BTreeSet;
use vb_core::frame::{CheckpointStepState, RunFrame, RunFrameCheckpointV1, StepState};
use vb_core::ids::StepIdx;
use vb_core::value::Taint;
use vb_core::workflow::{LifecycleCommand, LifecycleState, check_lifecycle_transition};

type CaseResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn step_state(name: &str) -> CaseResult<StepState> {
    Ok(match name {
        "Pending" => StepState::Pending,
        "Running" => StepState::Running,
        "Succeeded" => StepState::Succeeded,
        "Failed" => StepState::Failed,
        "Skipped" => StepState::Skipped,
        "Waiting" => StepState::Waiting,
        "Asking" => StepState::Asking,
        "Cancelled" => StepState::Cancelled,
        _ => return Err(format!("unknown step state {name}").into()),
    })
}

fn replay_step(step: StepIdx, before: &str, op: &str, outcome: &str, after: &str) -> CaseResult {
    use StepState as S;
    let mut expected = RunFrameCheckpointV1 {
        run_id: RunId::new(17),
        pc: StepIdx::new(1),
        executed: 23,
        max_parallel_in_flight: 7,
        parallel_in_flight: 3,
        states: vec![CheckpointStepState::Waiting, step_state(before)?.into()],
        slots: vec![Some(SlotValue::I64(41)), None],
        taint: vec![Taint::Secret, Taint::Clean],
    };
    let mut frame =
        RunFrame::from_checkpoint_v1(expected.clone()).map_err(|err| format!("{err:?}"))?;
    let result = match step_state(op)? {
        S::Pending => frame.mark_pending(step),
        S::Running => frame.mark_running(step),
        S::Succeeded => frame.mark_succeeded(step),
        S::Failed => frame.mark_failed(step),
        S::Skipped => frame.mark_skipped(step),
        S::Waiting => frame.mark_waiting(step),
        S::Asking => frame.mark_asking(step),
        S::Cancelled => frame.mark_cancelled(step),
        _ => return Err("new frame state is not in the inventory".into()),
    };
    let actual = match result {
        Ok(()) => "Ok",
        Err(vb_core::errors::CoreError::StepStateOutOfBounds { step: rejected })
            if rejected == step =>
        {
            "OutOfBounds"
        }
        Err(vb_core::errors::CoreError::InternalInvariantViolation {
            reason: vb_core::errors::InvariantKind::InvalidStateTransition,
        }) => "Invalid",
        Err(error) => return Err(error.into()),
    };
    check_assert_eq!(actual, outcome, "{before} -> {op}");
    *expected.states.get_mut(1).ok_or("missing observed step")? = step_state(after)?.into();
    check_assert_eq!(
        frame.checkpoint_v1(),
        expected,
        "{before} -> {op} at {step:?}"
    );
    Ok(())
}

fn replay_lifecycle(before: &str, op: &str, outcome: &str, after: &str) -> CaseResult {
    use LifecycleCommand as C;
    use LifecycleState as L;
    let state = match before {
        "Pending" => L::Pending,
        "Active" => L::Active,
        "WaitingAnswer" => L::WaitingAnswer,
        "Completed" => L::Completed,
        "Cancelled" => L::Cancelled,
        "Failed" => L::Failed,
        _ => return Err(format!("unknown lifecycle state {before}").into()),
    };
    let cmd = match op {
        "Cancel" => C::Cancel,
        "Resume" => C::Resume,
        "Retry" => C::Retry,
        "Answer" => C::Answer,
        _ => return Err(format!("unknown lifecycle command {op}").into()),
    };
    let accepted = check_lifecycle_transition(state, cmd);
    check_assert_eq!(
        if accepted { "Ok" } else { "Invalid" },
        outcome,
        "{before}/{op}"
    );
    check_assert_eq!(
        if state.is_terminal() {
            "Terminal"
        } else {
            "Nonterminal"
        },
        after,
        "{before}/{op}"
    );
    Ok(())
}

fn runtime_state(name: &str) -> CaseResult<Option<RuntimeState>> {
    Ok(match name {
        "None" => None,
        "Initial" => Some(RuntimeState::Initial),
        "Running" => Some(RuntimeState::Running),
        "Resumable" => Some(RuntimeState::Resumable),
        "Resuming" => Some(RuntimeState::Resuming),
        "Failed" => Some(RuntimeState::Failed),
        _ => return Err(format!("unknown runtime state {name}").into()),
    })
}

fn apply(shard: &mut Shard, run: RunId, op: &str) -> CaseResult<Result<(), RuntimeError>> {
    use RuntimeEvent as E;
    let event = match op {
        "Submit" => E::Submit,
        "Resume" => E::Resume,
        "ResumeRollback" => E::ResumeRollback,
        "DriveContinue" => E::DriveContinue,
        "DriveFinished" => E::DriveFinished,
        "AwaitAction" => E::AwaitAction,
        "AwaitTimer" => E::AwaitTimer,
        "Fail" => E::Fail,
        "TerminalRemove" => E::TerminalRemove,
        write => {
            return Ok(shard
                .runtime_state_insert(run, runtime_state(write)?.ok_or("invalid write")?)
                .map(|_| ()));
        }
    };
    Ok(shard.apply(run, event))
}

fn replay_shard(owner: &str, before: &str, op: &str, outcome: &str, after: &str) -> CaseResult {
    let mut shard = Shard::new(small_config())?;
    let run = RunId::new(1);
    if owner != "Missing" {
        let workflow = require_workflow("suspended", suspended_workflow())?;
        submit_run(
            &mut shard,
            run,
            workflow,
            &[(SlotIdx::ZERO, SlotValue::I64(0))],
        );
        match owner {
            "Installed" => {}
            "CheckedOut" => {
                let _state = shard.take_run_state(run)?;
            }
            "Terminal" => {
                let state = shard.take_run_state(run)?;
                shard.finish_run_after_journaled(run, state)?;
            }
            _ => return Err(format!("unknown shard owner {owner}").into()),
        }
    }
    match runtime_state(before)? {
        Some(state) => {
            shard.runtime_state_insert(run, state)?;
        }
        None => {
            shard.apply(run, RuntimeEvent::TerminalRemove)?;
        }
    }
    check_assert_eq!(
        shard.runtime_state_get(run),
        runtime_state(before)?,
        "{owner}/{before}"
    );
    let result = apply(&mut shard, run, op)?;
    let actual = match result {
        Ok(()) => "Ok",
        Err(RuntimeError::RunNotFound) => "NotFound",
        Err(RuntimeError::RunAlreadyExists) => "AlreadyExists",
        Err(RuntimeError::UnsupportedOperation {
            operation: "runtime_state_failed_terminal_split",
        }) => "TerminalSplit",
        Err(error) => return Err(error.into()),
    };
    check_assert_eq!(actual, outcome, "{owner}/{before}/{op}");
    check_assert_eq!(
        shard.runtime_state_get(run),
        runtime_state(after)?,
        "{owner}/{before}/{op}"
    );
    check_assert_eq!(shard.run_state_contains(run), owner == "Installed");
    check_assert_eq!(shard.checked_out_run_contains(run), owner == "CheckedOut");
    check_assert_eq!(shard.terminal_runs_contains(run), owner == "Terminal");
    Ok(())
}

#[test]
fn control_inventory_replays_every_tlc_state_operation() -> CaseResult {
    let mut seen = BTreeSet::new();
    let mut counts = (0, 0, 0);
    for row in include_str!("../../../tests/fixtures/control_inventory.tsv").lines() {
        let fields: Vec<_> = row.split('\t').collect();
        let [layer, owner, before, op, outcome, after] = fields.as_slice() else {
            return Err(format!("invalid TLC control inventory row {row}").into());
        };
        check_condition!(
            seen.insert((*layer, *owner, *before, *op)),
            "duplicate {row}"
        );
        match (*layer, *owner) {
            ("Step", "Frame") => {
                replay_step(StepIdx::new(1), before, op, outcome, after)?;
                counts.0 += 1;
            }
            ("Step", "FrameMissingStep") => {
                for index in [2, u16::MAX] {
                    replay_step(StepIdx::new(index), before, op, outcome, after)?;
                }
                counts.0 += 1;
            }
            ("Journal", "Lifecycle") | ("AnswerGuard" | "HistoryGuard", _) => continue,
            ("Lifecycle", "Workflow") => {
                replay_lifecycle(before, op, outcome, after)?;
                counts.1 += 1;
            }
            ("Shard", _) => {
                replay_shard(owner, before, op, outcome, after)?;
                counts.2 += 1;
            }
            _ => return Err(format!("invalid TLC control layer {row}").into()),
        }
    }
    check_assert_eq!(counts, (128, 24, 168));
    Ok(())
}
