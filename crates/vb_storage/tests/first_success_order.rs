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
    CompiledWorkflow::try_from_concurrent_parts(WorkflowParts {
        name: "fallback".into(),
        digest: WorkflowDigest::from_bytes([3; 32]),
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
    })
    .map_err(|e| format!("{e:?}"))
}
fn check(first: bool, failed: Option<u16>, next: u16, accept: bool) -> Result<(), String> {
    let plan = plan(first)?;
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
