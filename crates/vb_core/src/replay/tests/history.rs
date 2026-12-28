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
        let page = self.pages.snapshot(s(1)).map_or(0, |it| it.cursor);
        Ok(format!(
            "{}|{}|{}|{}|{}|-|{result}",
            run.pc().get(),
            run.executed(),
            slots.join(","),
            run.parallel_in_flight(),
            page
        ))
    }
    fn advance(
        &mut self,
        case: &str,
        plan: &CompiledWorkflow,
        run: &mut RunFrame,
    ) -> Fallible<&'static str> {
        let node = plan.node(run.pc()).ok_or("no current node")?;
        let action = if case == "Retry" {
            step::replay_step(node, run, &mut self.store, plan)
        } else {
            step::replay_step_with_collect(node, run, &mut self.store, plan, &mut self.pages)
        };
        match action {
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
    for case in ["True", "False", "Missing", "Retry"] {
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
        for tick in 1..=16 {
            let result = walk.advance(case, &plan, &mut run)?;
            let row = format!("{case}|{tick}|{}", walk.snapshot(&run, result)?);
            if !remaining.remove(row.as_str()) {
                return Err(format!("unexpected edge: {row}").into());
            }
            if result != "go" {
                break;
            }
        }
    }
    assert!(remaining.is_empty(), "missing: {remaining:?}");
    Ok(())
}
