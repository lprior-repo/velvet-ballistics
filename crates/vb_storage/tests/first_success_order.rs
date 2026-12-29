#![forbid(unsafe_code)]
use vb_core::ids::WorkflowDigest;
use vb_core::workflow::{ResourceContract, WorkflowParts, node};
use vb_core::{
    CompiledNodeKind as K, CompiledWorkflow, ConstIdx, ConstValue, ExprIdx, ExprOp, ExprProgram,
    RunId, SlotIdx, StepIdx,
};
use vb_storage::recovery::replay::{
    replay_events_for_plan, summary::apply::summarize_with_workflow,
};
use vb_storage::recovery::{ActionReplayTracker, RecoveryError};
use vb_storage::{EventSeq, JournalEvent as E};

use vb_core::policy::RuntimePolicy;
use vb_storage::{FjallJournal, RunHeaderRecord, RunInputsRecord};
type TestResult = Result<(), Box<dyn std::error::Error>>;

fn plan(first: bool) -> Result<CompiledWorkflow, String> {
    let s = StepIdx::new;
    let branches = Box::new([s(1), s(3)]);
    let join = s(5);
    let owner = s(0);
    let start = if first {
        K::FirstSuccessStart { branches, join }
    } else {
        K::TogetherConcurrentStart { branches, join }
    };
    let result = Some(SlotIdx::new(1));
    let end = K::ConcurrentLaneEnd { owner, result };
    let out = SlotIdx::new(2);
    let nodes = Box::new([
        node(owner, start, None, None),
        node(
            s(1),
            K::EvalExpr {
                expr: ExprIdx::new(0),
            },
            result,
            Some(s(2)),
        ),
        node(s(2), end.clone(), None, Some(join)),
        node(
            s(3),
            K::SetConst {
                value: ConstIdx::new(0),
            },
            result,
            Some(s(4)),
        ),
        node(s(4), end, None, Some(join)),
        node(
            join,
            K::ConcurrentGroupJoin { owner },
            Some(out),
            Some(s(6)),
        ),
        node(s(6), K::Finish { result: out }, None, None),
    ]);
    let expr = ExprProgram::try_from_ops(Box::new([
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(1)),
        ExprOp::Div,
    ]))
    .map_err(|e| e.to_string())?;
    let mut parts = WorkflowParts {
        name: "fallback".into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes,
        expressions: Box::new([expr]),
        accessors: Box::new([]),
        constants: Box::new([ConstValue::I64(42), ConstValue::I64(0)]),
        slot_count: 3,
        symbols_count: 0,
        entry: owner,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
        input_slots: Box::new([]),
    };
    let bytes = postcard::to_allocvec(&parts).map_err(|e| e.to_string())?;
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&bytes).into());
    CompiledWorkflow::try_from_concurrent_parts(parts).map_err(|e| format!("{e:?}"))
}

fn history(plan: &CompiledWorkflow, failed: Option<u16>, next: u16) -> Vec<E> {
    let run = RunId::new(1);
    let start = |i, n| E::StepStarted {
        run,
        seq: EventSeq::new(i),
        step: StepIdx::new(n),
        attempt: 1,
    };
    let mut rows = vec![
        E::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: plan.digest(),
        },
        start(1, 0),
        start(2, 1),
    ];
    if let Some(n) = failed {
        rows.push(E::StepFailed {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::new(n),
            attempt: 1,
        });
    }
    rows.push(start(if failed.is_some() { 4 } else { 3 }, next));
    rows
}

fn check(first: bool, failed: Option<u16>, next: u16, accept: bool) -> Result<(), String> {
    let plan = plan(first)?;
    let rows = history(&plan, failed, next);
    let replay =
        replay_events_for_plan(&rows, &mut ActionReplayTracker::new(), &plan, &[]).map(|_| ());
    let summary = summarize_with_workflow(&rows, &plan).map(|_| ());
    for result in [&replay, &summary] {
        match result {
            Ok(()) if accept => (),
            Err(RecoveryError::ReplayDivergence { step, .. })
                if !accept && *step == StepIdx::new(next) =>
            {
                ()
            }
            _ => {
                return Err(format!(
                    "first={first} failed={failed:?} next={next} replay={replay:?} summary={summary:?}"
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn failed_expression_enters_immediate_fallback() -> Result<(), String> {
    check(true, Some(1), 3, true)
}

#[test]
fn fallback_requires_matching_failure_owner_and_entry() -> Result<(), String> {
    check(true, None, 2, true)?;
    check(true, None, 3, false)?;
    check(true, Some(0), 3, false)?;
    check(false, Some(1), 3, false)?;
    check(true, Some(1), 4, false)?;
    check(true, Some(1), 5, false)
}

#[test]
fn two_lane_transition_model_matches_both_consumers() -> Result<(), String> {
    // At expression 1 the ordinary choices are retry (1) or lane end (2).
    // Only its own failure in first-success adds entry 3 to that set.
    for first in [false, true] {
        for failed in std::iter::once(None).chain((0..=6).map(Some)) {
            for next in 0..=6 {
                let allowed = matches!(next, 1 | 2) || (first && failed == Some(1) && next == 3);
                check(first, failed, next, allowed)?;
            }
        }
    }
    Ok(())
}

fn seeded_run(journal: &FjallJournal, workflow: &CompiledWorkflow, run: RunId) -> TestResult {
    let artifact =
        vb_storage::admission::prepare_compiled_artifact(workflow, RuntimePolicy::Strict, &[])?;
    let source = vb_storage::WorkflowSourceRecord {
        digest: WorkflowDigest::from_bytes(blake3::hash(b"seeded").into()),
        source: b"seeded".to_vec(),
    };
    let inputs = RunInputsRecord::new(run, artifact.digest, source.digest, workflow, Box::new([]))?;
    let header = RunHeaderRecord {
        run,
        workflow_id: vb_core::WorkflowId::new(0),
        compiled_digest: workflow.digest(),
        status: 0,
        accepted_at_ms: 123,
    };
    let submission = vb_storage::RunSubmission::new(source, artifact, inputs, header)?;
    journal.commit_run_submission(&submission, RuntimePolicy::Strict)?;
    Ok(())
}

#[test]
fn bound_journal_checks_fallback_after_reopen() -> TestResult {
    let workflow = plan(true)?;
    let run = RunId::new(1);
    for next in [3, 4] {
        let dir = tempfile::tempdir()?;
        let rows = {
            let journal = FjallJournal::open(dir.path(), None)?;
            seeded_run(&journal, &workflow, run)?;
            let mut rows = journal.events_for_run_full(run)?;
            for mut row in history(&workflow, Some(1), next).into_iter().skip(1) {
                match &mut row {
                    E::StepStarted { seq, .. } | E::StepFailed { seq, .. } => {
                        *seq = EventSeq::new(u64::try_from(rows.len())?);
                    }
                    _ => return Err("unexpected non-step row".into()),
                }
                journal.append_strict(&row)?;
                rows.push(row);
            }
            rows
        };
        let journal = FjallJournal::open(dir.path(), None)?;
        let result = vb_storage::recovery::recover_run_for_plan(
            &journal,
            run,
            &mut ActionReplayTracker::new(),
        );
        match result {
            Ok(recovered) if next == 3 && recovered == rows => (),
            Err(RecoveryError::ReplayDivergence { step, .. })
                if next == 4 && step == StepIdx::new(4) =>
            {
                ()
            }
            other => return Err(format!("unexpected recovery for {next}: {other:?}").into()),
        }
    }
    Ok(())
}

#[test]
fn vb096_redriven_lane_cannot_borrow_a_previous_attempt_failure() -> TestResult {
    let workflow = plan(true)?;
    let run = RunId::new(1);
    let step = StepIdx::new(1);
    let mut rows = history(&workflow, None, 1);
    rows.pop();
    let payload = vec![1, 2, 3];
    rows.extend([
        E::RunFailedEvent {
            run,
            seq: EventSeq::new(3),
            attempt: 1,
        },
        E::RetryCheckpoint {
            run,
            seq: EventSeq::new(4),
            step,
            attempt: 2,
            payload_digest: *blake3::hash(&payload).as_bytes(),
            payload,
        },
        E::StepStarted {
            run,
            seq: EventSeq::new(5),
            step,
            attempt: 2,
        },
    ]);
    for attempt in [1, 2] {
        let mut events = rows.clone();
        events.extend([
            E::StepFailed {
                run,
                seq: EventSeq::new(6),
                step,
                attempt,
            },
            E::StepStarted {
                run,
                seq: EventSeq::new(7),
                step: StepIdx::new(3),
                attempt: 2,
            },
        ]);
        match replay_events_for_plan(&events, &mut ActionReplayTracker::new(), &workflow, &[]) {
            Ok(replayed) if attempt == 2 && replayed == events => (),
            Err(RecoveryError::ReplayDivergence { step, .. })
                if attempt == 1 && step == StepIdx::new(3) =>
            {
                ()
            }
            result => return Err(format!("failure attempt {attempt}: {result:?}").into()),
        }
    }
    Ok(())
}
