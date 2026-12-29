//! Each TLC row checks one production transition, retaining the frame, store
//! and pagination map across the whole walk. Never feed expected PCs back in.
use super::*;
use crate::replay::step::{self, ReplayCollectStates};
use crate::workflow::{CompiledNodeKind as K, CompiledWorkflow, node};
use std::collections::BTreeSet;
type Fallible<T> = Result<T, Box<dyn std::error::Error>>;
fn p(n: u16) -> StepIdx {
    StepIdx::new(n)
}
fn s(n: u16) -> SlotIdx {
    SlotIdx::new(n)
}
fn n(id: u16, kind: K, out: Option<u16>, next: Option<u16>) -> CompiledNode {
    node(p(id), kind, out.map(s), next.map(p))
}
fn finish(id: u16, result: u16) -> CompiledNode {
    n(id, K::Finish { result: s(result) }, None, None)
}
fn scalar() -> Vec<CompiledNode> {
    vec![
        n(
            0,
            K::SetConst {
                value: ConstIdx::new(0),
            },
            Some(1),
            Some(1),
        ),
        n(1, K::Copy { source: s(0) }, Some(2), Some(2)),
        n(
            2,
            K::EvalExpr {
                expr: ExprIdx::new(0),
            },
            Some(3),
            Some(3),
        ),
        n(
            3,
            K::BuildList {
                items: Box::new([s(1), s(3)]),
            },
            Some(4),
            Some(4),
        ),
        n(
            4,
            K::BuildObject {
                fields: Box::new([(SymbolId::new(0), s(2))]),
            },
            Some(5),
            Some(5),
        ),
        n(
            5,
            K::ChooseSlot {
                branches: Box::new([SlotBranch {
                    condition: s(2),
                    target: p(6),
                }]),
                otherwise: Some(p(7)).into(),
            },
            None,
            None,
        ),
        n(6, K::Nop, None, Some(7)),
        n(
            7,
            K::Choose {
                branches: Box::new([ExprBranch {
                    condition: ExprIdx::new(0),
                    target: p(8),
                }]),
                otherwise: Some(p(9)).into(),
            },
            None,
            None,
        ),
        n(8, K::Jump { target: p(9) }, None, None),
        finish(9, 5),
    ]
}
fn plan(case: &str) -> Fallible<CompiledWorkflow> {
    let nodes = match case {
        "True" | "False" | "Missing" => scalar(),
        "Pages" | "Empty" => pages(),
        "Each" | "Reduce" => iterations(case == "Each"),
        "Repeat" => repeat(),
        "Together" => together(),
        "First" | "All" => fixed(case == "First"),
        "Fan" | "Trace" | "Lane" | "Denied" => return fan(),
        "Boundary" => boundary(),
        "Failure" | "Wrong" => failure(),
        "Retry" => vec![
            n(
                0,
                K::RetryCheck {
                    policy_slot: s(1),
                    body: p(1),
                    exhausted: p(2),
                },
                None,
                None,
            ),
            n(1, K::Jump { target: p(0) }, None, None),
            finish(2, 1),
        ],
        _ => return Err(case.to_owned().into()),
    };
    let expr = ExprProgram::try_from_ops(Box::new([ExprOp::LoadSlot(s(2))]))?;
    let mut parts = make_parts(nodes, vec![ConstValue::I64(7)], vec![expr]);
    parts.symbols_count = 1;
    parts.resource_contract.max_retry_attempts = 1;
    // Isolate replay from the compiler's slot-flow rules, including invalid inputs.
    Ok(CompiledWorkflow::from_parts_unchecked(parts))
}
fn cell(store: &ValueStore, v: SlotValue, t: Taint) -> Fallible<String> {
    let mut text = match t {
        Taint::Clean => String::from("c"),
        Taint::Secret => String::from("s"),
        _ => return Err(format!("unexpected taint {t:?}").into()),
    };
    match v {
        SlotValue::I64(i) => text.push_str(&i.to_string()),
        SlotValue::Bool(b) => text.push(if b { 'T' } else { 'F' }),
        SlotValue::List(id) => {
            text.push('[');
            for (item, label) in store.list_items_with_taint(id)? {
                text.push_str(&cell(store, item, label)?);
            }
            text.push(']');
        }
        SlotValue::Object(id) => {
            text.push('{');
            for field in store.object(id)? {
                text.push_str(&format!(
                    "{}:{}",
                    field.key.get(),
                    cell(store, field.value, field.taint)?
                ));
            }
            text.push('}');
        }
        _ => return Err(format!("unexpected cell {v:?}").into()),
    }
    Ok(text)
}
#[derive(Default)]
struct Walk {
    store: ValueStore,
    pages: ReplayCollectStates,
}
impl Walk {
    fn snapshot(&self, run: &RunFrame, result: &str) -> Fallible<String> {
        let mut slots = Vec::new();
        for slot in (0..6).map(s) {
            slots.push(match run.read_slot(slot) {
                Ok(v) => cell(&self.store, *v, run.read_taint(slot)?)?,
                Err(CoreError::SlotUninitialized { .. }) => "-".into(),
                Err(e) => return Err(e.into()),
            });
        }
        let page = if let Some(it) = self.pages.snapshot(s(1)) {
            check_assert_eq!(*run.read_slot(s(0))?, SlotValue::List(it.source));
            check_assert_eq!(*run.read_slot(s(1))?, SlotValue::List(it.current_page));
            check_assert_eq!(it.taint, run.read_taint(s(0))?);
            check_assert_eq!((it.page_size, it.item_count, it.limit), (1, 2, 2));
            it.cursor
        } else {
            0
        };
        Ok(format!(
            "{}|{}|{}|{}|{}|{}|{result}",
            run.pc().get(),
            run.executed(),
            slots.join(","),
            run.parallel_in_flight(),
            page,
            marks(run)?
        ))
    }
    fn advance(
        &mut self,
        case: &str,
        plan: &CompiledWorkflow,
        run: &mut RunFrame,
    ) -> Fallible<&'static str> {
        let node = plan.node(run.pc()).ok_or("no current node")?;
        let action = if matches!(case, "Trace" | "Denied") {
            if node.id == p(1) && run.step_state(node.id)? == crate::StepState::Succeeded {
                return match step::prepare_concurrent_trace_start(plan, run, node.id) {
                    Ok(()) => Ok("go"),
                    Err(ReplayError::Internal {
                        reason: "concurrent body lacks owner authority",
                    }) => Ok("refused"),
                    Err(e) => Err(format!("rearm {e:?}").into()),
                };
            }
            let a = step::replay_trace_step(node, run, &mut self.store, plan, &mut self.pages);
            if a.is_ok() && node.id <= p(1) {
                run.mark_succeeded(node.id)?;
            }
            a
        } else if case == "Retry" {
            step::replay_step(node, run, &mut self.store, plan)
        } else {
            step::replay_step_with_collect(node, run, &mut self.store, plan, &mut self.pages)
        };
        if matches!(case, "Failure" | "Wrong") && node.id == p(0) {
            run.mark_succeeded(node.id)?;
        }
        match action {
            Ok(ReplayAction::Suspended {
                kind: SuspensionKind::ActionPending,
                step,
            }) if step == p(1) => {
                let handler = if case == "Wrong" { p(4) } else { p(3) };
                match crate::replay::suspension::apply(
                    plan,
                    node,
                    run,
                    SuspensionKind::ActionPending,
                    crate::replay::ReplaySuspensionOutcome::ActionFailed { handler },
                ) {
                    Ok(next) if next == run.pc() => Ok("go"),
                    Err(ReplayError::NonDeterministicStep {
                        step,
                        kind: SuspensionKind::ActionPending,
                    }) if step == node.id => Ok("refused"),
                    other => Err(format!("resolution {other:?}").into()),
                }
            }
            Ok(ReplayAction::Continue(next)) if next == run.pc() => Ok("go"),
            Ok(ReplayAction::Finished) => Ok("end"),
            Err(ReplayError::SlotNotAvailable { slot }) if case == "Missing" && slot == s(0) => {
                Ok("refused")
            }
            Err(e) => Err(format!("{case}: {e:?}").into()),
            _ => Err("unexpected replay action".into()),
        }
    }
}
#[test]
fn history_replays_tlc_edges() -> Fallible<()> {
    let fixture = include_str!("../../../tests/fixtures/replay_history.txt");
    let mut remaining: BTreeSet<_> = fixture.lines().collect();
    for case in [
        "True", "False", "Missing", "Retry", "Pages", "Empty", "Each", "Reduce", "Repeat",
        "Together", "First", "All", "Fan", "Lane", "Trace", "Denied", "Boundary", "Failure",
        "Wrong",
    ] {
        let plan = plan(case)?;
        let mut walk = Walk::default();
        let mut run = RunFrame::new(
            RunId::new(1),
            plan.entry(),
            plan.node_count(),
            plan.slot_count(),
        )?;
        if matches!(case, "True" | "False") {
            run.write_slot_with_taint(s(0), SlotValue::Bool(case == "True"), Taint::Secret)?;
        }
        if matches!(
            case,
            "Pages" | "Empty" | "Each" | "Reduce" | "Trace" | "Fan" | "Lane" | "Denied"
        ) {
            let id = if case == "Empty" {
                walk.store.insert_list(Box::from([]))?
            } else {
                walk.store.insert_list_with_taint(
                    Box::new([SlotValue::I64(3), SlotValue::I64(5)]),
                    Box::new([Taint::Clean, Taint::Secret]),
                )?
            };
            run.write_slot_with_taint(s(0), SlotValue::List(id), Taint::Secret)?;
        }
        if matches!(case, "Lane" | "Denied") {
            run.set_pc(p(1))?;
            if case == "Denied" {
                run.mark_succeeded(p(1))?;
            }
        }
        if matches!(
            case,
            "Repeat" | "First" | "All" | "Together" | "Failure" | "Wrong"
        ) {
            run.write_slot_with_taint(s(0), SlotValue::I64(9), Taint::Secret)?;
        }
        for tick in 1_u16..=16 {
            let result = if case == "Boundary" {
                run = walk.prefix(&plan, tick.saturating_sub(1))?;
                if tick == 5 { "end" } else { "go" }
            } else {
                walk.advance(case, &plan, &mut run)?
            };
            if case == "Retry" && tick == 3 {
                let before = ReplayEngine::new(&plan)
                    .replay_frame_up_to(p(2), &mut walk.store)
                    .map_err(|e| format!("before {e:?}"))?;
                check_assert_eq!(
                    walk.snapshot(&before, result)?,
                    walk.snapshot(&run, result)?
                );
            }
            // The boundary fold must retain the same page map across the
            // back edge as individual journal steps do.
            if matches!(case, "Pages" | "Empty") && result == "end" {
                let input = (s(0), *run.read_slot(s(0))?, run.read_taint(s(0))?);
                let folded = ReplayEngine::new(&plan)
                    .replay_frame_at_boundary_with_inputs(p(4), &mut walk.store, &[input], |_| None)
                    .map_err(|e| format!("collect boundary {e:?}"))?;
                check_assert_eq!(
                    walk.snapshot(&folded, result)?,
                    walk.snapshot(&run, result)?
                );
            }
            let row = format!("{case}|{tick}|{}", walk.snapshot(&run, result)?);
            if !remaining.remove(row.as_str()) {
                return Err(format!("unexpected edge: {row}").into());
            }
            if result != "go" {
                break;
            }
        }
    }
    check_condition!(remaining.is_empty(), "missing: {remaining:?}");
    Ok(())
}

fn pages() -> Vec<CompiledNode> {
    let (body, done, collector_slot) = (p(1), p(3), s(1));
    vec![
        n(
            0,
            K::CollectStart {
                source: s(0),
                limit: 2.into(),
                page_size: 1,
                body,
                done,
            },
            Some(1),
            None,
        ),
        n(
            1,
            K::CollectPage {
                collector_slot,
                body: p(2),
                done,
            },
            None,
            None,
        ),
        n(
            2,
            K::CollectNext {
                collector_slot,
                body,
                done,
            },
            None,
            None,
        ),
        n(3, K::CollectFinish { collector_slot }, Some(2), Some(4)),
        finish(4, 2),
    ]
}
fn iterations(each: bool) -> Vec<CompiledNode> {
    let (body, done, input, iterator_slot, accumulator) = (p(1), p(3), s(0), s(1), s(2));
    let (start, work, next, join) = if each {
        (
            K::ForEachStart {
                input,
                item_slot: s(2),
                limit: 2.into(),
                body,
                done,
            },
            n(1, K::Nop, None, Some(2)),
            K::ForEachNext {
                iterator_slot,
                body,
                done,
            },
            K::ForEachJoin { output: input },
        )
    } else {
        (
            K::ReduceStart {
                input,
                accumulator,
                initial: ConstIdx::new(0),
                limit: 2,
                body,
                done,
            },
            n(1, K::Copy { source: input }, Some(2), Some(2)),
            K::ReduceNext {
                iterator_slot,
                accumulator,
                body,
                done,
            },
            K::ReduceFinish { accumulator },
        )
    };
    vec![
        n(0, start, Some(1), None),
        work,
        n(2, next, Some(if each { 2 } else { 0 }), None),
        n(3, join, Some(3), Some(4)),
        finish(4, 3),
    ]
}
fn repeat() -> Vec<CompiledNode> {
    let (done, attempt_slot) = (p(3), s(1));
    vec![
        n(
            0,
            K::RepeatStart {
                max_attempts: 2.into(),
                body: p(1),
                done,
            },
            Some(1),
            None,
        ),
        n(
            1,
            K::RepeatAttempt {
                attempt_slot,
                body: p(2),
                done,
            },
            None,
            None,
        ),
        n(2, K::RepeatCheck { attempt_slot, done }, None, Some(1)),
        n(3, K::RepeatFinish { result: s(0) }, Some(2), Some(4)),
        finish(4, 2),
    ]
}

fn together() -> Vec<CompiledNode> {
    let (join, accumulator) = (p(4), s(1));
    vec![
        n(
            0,
            K::TogetherStart {
                branches: Box::new([p(1), p(2)]),
                join,
            },
            Some(1),
            None,
        ),
        n(1, K::Copy { source: s(0) }, Some(2), Some(2)),
        n(
            2,
            K::TogetherBranch {
                branch: 1.into(),
                entry: p(3),
                join,
                accumulator,
            },
            Some(2),
            None,
        ),
        n(
            3,
            K::SetConst {
                value: ConstIdx::new(0),
            },
            Some(2),
            Some(4),
        ),
        n(
            4,
            K::TogetherJoin {
                branch_count: 2.into(),
                accumulator,
            },
            Some(2),
            Some(5),
        ),
        finish(5, 2),
    ]
}
fn fixed(first: bool) -> Vec<CompiledNode> {
    let (owner, join) = (p(0), p(5));
    let branches = vec![p(1), p(3)].into_boxed_slice();
    let start = if first {
        K::FirstSuccessStart { branches, join }
    } else {
        K::TogetherConcurrentStart { branches, join }
    };
    vec![
        n(0, start, None, None),
        n(1, K::Copy { source: s(0) }, Some(1), Some(2)),
        n(
            2,
            K::ConcurrentLaneEnd {
                owner,
                result: Some(s(1)),
            },
            None,
            Some(5),
        ),
        n(
            3,
            K::SetConst {
                value: ConstIdx::new(0),
            },
            Some(2),
            Some(4),
        ),
        n(
            4,
            K::ConcurrentLaneEnd {
                owner,
                result: Some(s(2)),
            },
            None,
            Some(5),
        ),
        n(5, K::ConcurrentGroupJoin { owner }, Some(3), Some(6)),
        finish(6, 3),
    ]
}
fn fan() -> Fallible<CompiledWorkflow> {
    let owner = p(0);
    let nodes = vec![
        n(
            0,
            K::ForEachConcurrentStart {
                input: s(0),
                item_slot: s(1),
                limit: 2.into(),
                at_once: 2.into(),
                body: p(1),
                join: p(2),
            },
            None,
            None,
        ),
        n(
            1,
            K::ConcurrentLaneEnd {
                owner,
                result: Some(s(1)),
            },
            None,
            Some(2),
        ),
        n(2, K::ConcurrentGroupJoin { owner }, Some(2), Some(3)),
        finish(3, 0),
    ];
    let mut parts = make_parts(nodes, vec![], vec![]);
    parts.input_slots = Box::new([CompiledInputSlot {
        slot: s(0),
        kind: InputSlotKind::List,
        constraint: CompiledInputConstraint::required(),
    }]);
    Ok(CompiledWorkflow::try_from_concurrent_parts(parts)?)
}
fn marks(run: &RunFrame) -> Fallible<String> {
    let mut result = String::new();
    for raw in 0..run.step_count() {
        match run.step_state(p(raw))? {
            crate::StepState::Succeeded => result.push('S'),
            crate::StepState::Pending => result.push('P'),
            crate::StepState::Failed => result.push('F'),
            other => return Err(format!("unexpected mark: {other:?}").into()),
        }
    }
    if result.chars().all(|c| c == 'P') {
        return Ok("-".into());
    }
    let len = result.trim_end_matches('P').len().max(2);
    Ok(result.chars().take(len).collect())
}

fn action() -> K {
    K::Do {
        action: ActionId::new(0),
        input: s(0),
    }
}
fn boundary() -> Vec<CompiledNode> {
    vec![
        n(0, action(), Some(1), Some(1)),
        n(
            1,
            K::Ask {
                prompt: s(1),
                timeout_slot: crate::workflow::Deadline::Unset,
            },
            None,
            Some(2),
        ),
        n(2, K::AskResume { answer: s(2) }, Some(3), Some(3)),
        n(
            3,
            K::WaitUntil {
                deadline_slot: s(0),
            },
            None,
            Some(4),
        ),
        finish(4, 3),
    ]
}
fn failure() -> Vec<CompiledNode> {
    let mut call = n(1, action(), Some(3), Some(2));
    call.routing.error = crate::workflow::ErrorRouting::Handler {
        handler: p(3),
        error_slot: Some(s(2)),
    };
    vec![
        n(
            0,
            K::TogetherStart {
                branches: Box::new([p(1)]),
                join: p(2),
            },
            Some(1),
            None,
        ),
        call,
        n(
            2,
            K::TogetherJoin {
                branch_count: 1.into(),
                accumulator: s(1),
            },
            Some(3),
            Some(4),
        ),
        n(
            3,
            K::ErrorHandler {
                body: p(4),
                handler: p(4),
                error_slot: Some(s(2)).into(),
            },
            None,
            None,
        ),
        finish(4, 2),
    ]
}
impl Walk {
    fn prefix(&mut self, plan: &CompiledWorkflow, target: u16) -> Fallible<RunFrame> {
        use crate::replay::ReplaySuspensionOutcome as O;
        let mut receipts = Vec::new();
        let taint = Taint::Secret;
        let run = ReplayEngine::new(plan)
            .replay_frame_at_boundary_with_inputs(
                p(target),
                &mut self.store,
                &[(s(0), SlotValue::I64(9), taint)],
                |node| {
                    receipts.push(node.id.get());
                    match node.kind {
                        K::Do { .. } => Some(O::ActionResult {
                            value: SlotValue::I64(8),
                            taint,
                        }),
                        K::Ask { .. } => Some(O::AskAnswered {
                            slot: s(2),
                            value: SlotValue::I64(6),
                            taint,
                        }),
                        K::WaitUntil { .. } => Some(O::WaitResolved),
                        _ => None,
                    }
                },
            )
            .map_err(|e| format!("boundary {target}: {e:?}"))?;
        check_assert_eq!(
            receipts,
            [0, 1, 3]
                .into_iter()
                .filter(|id| *id < target)
                .collect::<Vec<_>>()
        );
        Ok(run)
    }
}

#[path = "summary_failure.rs"]
mod summary_failure;
