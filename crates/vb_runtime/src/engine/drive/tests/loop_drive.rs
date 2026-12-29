#![forbid(unsafe_code)]

use super::common::{cn, fin, mkr, mkwfc};
use crate::engine::drive::drive_deterministic_full;
use crate::engine::types::{
    EvidenceCollector, EvidenceEvent, RetryPolicy, RuntimeEngineError, RuntimeSignal,
};
use crate::primitives::collect::CollectStates;
use vb_core::capability::CapabilitySet;
use vb_core::engine::{EngineError, StepBudget};
use vb_core::frame::{RunFrame, StepState};
use vb_core::ids::{ConstIdx, SlotIdx, StepIdx};
use vb_core::value::{ConstValue, SlotValue, Taint};
use vb_core::value_store::ValueStore;
use vb_core::workflow::{CompiledNodeKind, CompiledWorkflow};

const FIXTURE: &str = include_str!("../../../../tests/fixtures/loop_drive.txt");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    ForEachEmpty,
    ForEachTwo,
    ForEachLimit,
    ReduceEmpty,
    ReduceTwo,
    ReduceLimit,
    RepeatOne,
    RepeatTwo,
    RepeatAttempt,
}

impl Case {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "foreach_empty" => Ok(Self::ForEachEmpty),
            "foreach_two" => Ok(Self::ForEachTwo),
            "foreach_limit" => Ok(Self::ForEachLimit),
            "reduce_empty" => Ok(Self::ReduceEmpty),
            "reduce_two" => Ok(Self::ReduceTwo),
            "reduce_limit" => Ok(Self::ReduceLimit),
            "repeat_one" => Ok(Self::RepeatOne),
            "repeat_two" => Ok(Self::RepeatTwo),
            "repeat_attempt" => Ok(Self::RepeatAttempt),
            other => Err(format!("unknown loop replay case {other}")),
        }
    }

    fn is_foreach(self) -> bool {
        matches!(
            self,
            Self::ForEachEmpty | Self::ForEachTwo | Self::ForEachLimit
        )
    }

    fn is_reduce(self) -> bool {
        matches!(
            self,
            Self::ReduceEmpty | Self::ReduceTwo | Self::ReduceLimit
        )
    }

    fn item_count(self) -> usize {
        match self {
            Self::ForEachEmpty | Self::ReduceEmpty => 0,
            Self::ForEachTwo | Self::ReduceTwo | Self::ForEachLimit | Self::ReduceLimit => 2,
            _ => 0,
        }
    }

    fn limit(self) -> u32 {
        if self == Self::ForEachLimit || self == Self::ReduceLimit {
            1
        } else {
            2
        }
    }

    fn repeat_max(self) -> u16 {
        if self == Self::RepeatOne { 1 } else { 2 }
    }
}

struct Replay {
    workflow: CompiledWorkflow,
    run: RunFrame,
    store: ValueStore,
    evidence: EvidenceCollector,
    collect: CollectStates,
}

impl Replay {
    fn new(case: Case) -> Result<Self, String> {
        let workflow = build(case)?;
        let mut run = mkr(6, 7)?;
        let mut store = ValueStore::new();
        let items = match case.item_count() {
            0 => Vec::new(),
            _ => vec![SlotValue::I64(7), SlotValue::I64(9)],
        };
        if case.is_foreach() || case.is_reduce() {
            let source = store.insert_list(items.into_boxed_slice()).map_err(debug)?;
            run.write_slot_with_taint(SlotIdx::new(0), SlotValue::List(source), Taint::Secret)
                .map_err(debug)?;
        }
        if case.is_foreach() {
            let empty = store.insert_list([]).map_err(debug)?;
            run.write_slot_with_taint(SlotIdx::new(5), SlotValue::List(empty), Taint::Secret)
                .map_err(debug)?;
        }
        Ok(Self {
            workflow,
            run,
            store,
            evidence: EvidenceCollector::new(),
            collect: CollectStates::new(),
        })
    }

    fn drive_one(&mut self, budget: &mut StepBudget) -> Result<RuntimeSignal, RuntimeEngineError> {
        drive_deterministic_full(
            &self.workflow,
            &mut self.run,
            budget,
            &mut self.store,
            &[],
            RetryPolicy::NEVER,
            &mut self.evidence,
            &mut self.collect,
            &CapabilitySet::empty(),
            1,
        )
    }
}

fn build(case: Case) -> Result<CompiledWorkflow, String> {
    let nodes = if case.is_foreach() {
        let limit = case.limit();
        vec![
            cn(
                0,
                Some(2),
                None,
                CompiledNodeKind::ForEachStart {
                    input: SlotIdx::new(0),
                    item_slot: SlotIdx::new(1),
                    limit: limit.into(),
                    body: StepIdx::new(1),
                    done: StepIdx::new(3),
                },
            ),
            cn(
                1,
                Some(5),
                Some(2),
                CompiledNodeKind::BuildList {
                    items: Box::from([SlotIdx::new(1)]),
                },
            ),
            cn(
                2,
                Some(1),
                None,
                CompiledNodeKind::ForEachNext {
                    iterator_slot: SlotIdx::new(2),
                    body: StepIdx::new(1),
                    done: StepIdx::new(3),
                },
            ),
            cn(
                3,
                Some(6),
                Some(4),
                CompiledNodeKind::ForEachJoin {
                    output: SlotIdx::new(5),
                },
            ),
            fin(4, 6),
        ]
    } else if case.is_reduce() {
        let limit = case.limit();
        vec![
            cn(
                0,
                Some(2),
                None,
                CompiledNodeKind::ReduceStart {
                    limit,
                    input: SlotIdx::new(0),
                    accumulator: SlotIdx::new(1),
                    initial: ConstIdx::new(0),
                    body: StepIdx::new(1),
                    done: StepIdx::new(3),
                },
            ),
            cn(
                1,
                Some(1),
                Some(2),
                CompiledNodeKind::Copy {
                    source: SlotIdx::new(0),
                },
            ),
            cn(
                2,
                Some(0),
                None,
                CompiledNodeKind::ReduceNext {
                    iterator_slot: SlotIdx::new(2),
                    accumulator: SlotIdx::new(1),
                    body: StepIdx::new(1),
                    done: StepIdx::new(3),
                },
            ),
            cn(
                3,
                Some(4),
                Some(4),
                CompiledNodeKind::ReduceFinish {
                    accumulator: SlotIdx::new(1),
                },
            ),
            fin(4, 4),
        ]
    } else if case == Case::RepeatAttempt {
        vec![
            cn(
                0,
                Some(0),
                None,
                CompiledNodeKind::RepeatStart {
                    max_attempts: 2.into(),
                    body: StepIdx::new(1),
                    done: StepIdx::new(4),
                },
            ),
            cn(
                1,
                None,
                Some(2),
                CompiledNodeKind::RepeatAttempt {
                    attempt_slot: SlotIdx::new(0),
                    body: StepIdx::new(2),
                    done: StepIdx::new(4),
                },
            ),
            cn(
                2,
                Some(3),
                Some(3),
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
            ),
            cn(
                3,
                Some(0),
                Some(1),
                CompiledNodeKind::RepeatCheck {
                    attempt_slot: SlotIdx::new(0),
                    done: StepIdx::new(4),
                },
            ),
            cn(
                4,
                Some(5),
                Some(5),
                CompiledNodeKind::RepeatFinish {
                    result: SlotIdx::new(3),
                },
            ),
            fin(5, 5),
        ]
    } else {
        vec![
            cn(
                0,
                Some(0),
                None,
                CompiledNodeKind::RepeatStart {
                    max_attempts: case.repeat_max().into(),
                    body: StepIdx::new(1),
                    done: StepIdx::new(4),
                },
            ),
            cn(
                1,
                Some(3),
                Some(2),
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
            ),
            cn(
                2,
                Some(4),
                Some(3),
                CompiledNodeKind::Copy {
                    source: SlotIdx::new(3),
                },
            ),
            cn(
                3,
                Some(0),
                Some(1),
                CompiledNodeKind::RepeatCheck {
                    attempt_slot: SlotIdx::new(0),
                    done: StepIdx::new(4),
                },
            ),
            cn(
                4,
                Some(5),
                Some(5),
                CompiledNodeKind::RepeatFinish {
                    result: SlotIdx::new(4),
                },
            ),
            fin(5, 5),
        ]
    };
    mkwfc(
        nodes,
        7,
        vec![ConstValue::I64(42)],
        if case.is_foreach() {
            &[0, 5]
        } else if case.is_reduce() {
            &[0]
        } else {
            &[]
        },
    )
}

fn debug<E: std::fmt::Debug>(error: E) -> String {
    format!("{error:?}")
}

fn kind_name(kind: &CompiledNodeKind) -> Result<&'static str, String> {
    match kind {
        CompiledNodeKind::ForEachStart { .. } => Ok("ForEachStart"),
        CompiledNodeKind::ForEachNext { .. } => Ok("ForEachNext"),
        CompiledNodeKind::ForEachJoin { .. } => Ok("ForEachJoin"),
        CompiledNodeKind::ReduceStart { .. } => Ok("ReduceStart"),
        CompiledNodeKind::ReduceNext { .. } => Ok("ReduceNext"),
        CompiledNodeKind::ReduceFinish { .. } => Ok("ReduceFinish"),
        CompiledNodeKind::RepeatStart { .. } => Ok("RepeatStart"),
        CompiledNodeKind::RepeatAttempt { .. } => Ok("RepeatAttempt"),
        CompiledNodeKind::RepeatCheck { .. } => Ok("RepeatCheck"),
        CompiledNodeKind::RepeatFinish { .. } => Ok("RepeatFinish"),
        CompiledNodeKind::SetConst { .. } => Ok("SetConst"),
        CompiledNodeKind::Copy { .. } => Ok("Copy"),
        CompiledNodeKind::Finish { .. } => Ok("Finish"),
        CompiledNodeKind::BuildList { .. } => Ok("BuildList"),
        other => Err(format!("unexpected node in loop fixture: {other:?}")),
    }
}

fn status_code(run: &RunFrame) -> Result<String, String> {
    (0..6)
        .map(|raw| {
            let state = run.step_state(StepIdx::new(raw)).map_err(debug)?;
            Ok(match state {
                StepState::Pending => 'P',
                StepState::Running => 'R',
                StepState::Succeeded => 'S',
                StepState::Failed => 'F',
                StepState::Waiting => 'W',
                StepState::Asking => 'A',
                StepState::Cancelled => 'C',
                StepState::Skipped => 'K',
                other => return Err(format!("unmodeled state {other:?}")),
            })
        })
        .collect()
}

fn value_code(store: &ValueStore, value: SlotValue, taint: Taint) -> Result<String, String> {
    let mut text = match value {
        SlotValue::I64(n) => n.to_string(),
        SlotValue::List(id) => {
            let mut s = String::from("[");
            for (i, v) in store.list(id).map_err(debug)?.iter().enumerate() {
                if i != 0 {
                    s.push(',');
                }
                let SlotValue::I64(n) = v else {
                    return Err(format!("unexpected list value {v:?}"));
                };
                s.push_str(&n.to_string());
            }
            s.push(']');
            s
        }
        _ => return Err(format!("unexpected slot value {value:?}")),
    };
    text.push(match taint {
        Taint::Clean => 'C',
        Taint::Secret => 'S',
        other => return Err(debug(other)),
    });
    Ok(text)
}
fn slots(replay: &Replay) -> Result<String, String> {
    (0..7)
        .map(|raw| {
            let slot = SlotIdx::new(raw);
            match replay.run.read_slot(slot) {
                Ok(value) => value_code(
                    &replay.store,
                    *value,
                    replay.run.read_taint(slot).map_err(debug)?,
                ),
                Err(vb_core::CoreError::SlotUninitialized { slot: s }) if s == slot => {
                    Ok("-".into())
                }
                Err(e) => Err(debug(e)),
            }
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|v| v.join(";"))
}
fn effects(store: &ValueStore, events: &[EvidenceEvent]) -> Result<String, String> {
    events
        .iter()
        .map(|e| {
            Ok(match e {
                EvidenceEvent::StepStarted { step } => format!("B{}", step.get()),
                EvidenceEvent::StepSucceeded { step, output } => format!(
                    "Y{}:{}",
                    step.get(),
                    output.map_or_else(|| "-".into(), |s| s.get().to_string())
                ),
                EvidenceEvent::SlotWritten {
                    slot,
                    value,
                    taint,
                    extra: None,
                } => format!("W{}={}", slot.get(), value_code(store, *value, *taint)?),
                other => return Err(format!("unexpected loop evidence {other:?}")),
            })
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|v| v.join(","))
}
// Run the public legacy primitive and legacy dispatch from the same pre-edge
// frame. Only the full driver owns rearming the rest of the body and evidence.
fn legacy_advance(replay: &Replay) -> Result<Option<(RunFrame, ValueStore)>, String> {
    use crate::primitives::{for_each, reduce, repeat};
    let step = replay.run.pc();
    let node = replay.workflow.node(step).ok_or("missing legacy node")?;
    let output = node.output.slot();
    let mut run = replay.run.clone();
    let mut store = replay.store.clone();
    let signal = match node.kind {
        CompiledNodeKind::ForEachNext {
            iterator_slot,
            body,
            done,
        } => for_each::for_each_next(&mut run, &mut store, iterator_slot, body, done, output),
        CompiledNodeKind::ReduceNext {
            iterator_slot,
            accumulator,
            body,
            done,
        } => reduce::reduce_next(
            &mut run,
            &mut store,
            iterator_slot,
            accumulator,
            body,
            done,
            output,
        ),
        CompiledNodeKind::RepeatCheck { attempt_slot, done } => {
            repeat::repeat_check(&mut run, attempt_slot, done, node.routing.next.step(), step)
        }
        _ => return Ok(None),
    }
    .map_err(debug)?;
    check_assert_eq!(signal, vb_core::EngineSignal::Continue);
    let mut dispatched = replay.run.clone();
    let mut values = replay.store.clone();
    let result = crate::engine::execute_node_full(
        &replay.workflow,
        &mut dispatched,
        &mut values,
        node,
        &[],
        RetryPolicy::NEVER,
        &mut CollectStates::new(),
        &CapabilitySet::empty(),
        1,
    )
    .map_err(debug)?;
    check_condition!(matches!(result, RuntimeSignal::Continue));
    check_assert_eq!(dispatched, run);
    check_assert_eq!(values, store);
    if run.pc() < step {
        check_assert_eq!(run.step_state(run.pc()).map_err(debug)?, StepState::Pending);
    }
    Ok(Some((run, store)))
}
fn drive(name: &str, rows: &mut std::collections::BTreeSet<&str>) -> Result<(), String> {
    let mut replay = Replay::new(Case::parse(name)?)?;
    for turn in 0..9 {
        let before = replay.run.pc();
        let node = replay.workflow.node(before).ok_or("missing loop step")?;
        let kind = kind_name(&node.kind)?;
        let mut budget = StepBudget::new(1);
        let legacy = legacy_advance(&replay)?;
        let result = replay.drive_one(&mut budget);
        if let Some((run, store)) = legacy {
            check_assert_eq!(run.pc(), replay.run.pc());
            check_assert_eq!(run.executed(), replay.run.executed());
            check_assert_eq!(store, replay.store);
            for slot in (0..7).map(SlotIdx::new) {
                check_assert_eq!(run.read_slot(slot), replay.run.read_slot(slot));
                check_assert_eq!(run.read_taint(slot), replay.run.read_taint(slot));
            }
        }
        if budget.remaining() != 0 {
            return Err("loop step not charged".into());
        }
        let outcome = match result {
            Ok(RuntimeSignal::StepBudgetExhausted) => "Cut",
            Ok(RuntimeSignal::Finished(value)) => {
                let CompiledNodeKind::Finish { result } = replay
                    .workflow
                    .node(before)
                    .ok_or("finish node missing")?
                    .kind
                else {
                    return Err("unexpected early finish".into());
                };
                if *replay.run.read_slot(result).map_err(debug)? != value {
                    return Err("wrong loop result".into());
                }
                "Finished"
            }
            Err(RuntimeEngineError::Core(EngineError::IterationLimitExceeded { resource })) => {
                resource
            }
            other => return Err(debug(other)),
        };
        let events = replay.evidence.drain();
        let prefix = format!("{kind}|{name}|{turn}|");
        let row = format!(
            "{prefix}{}|{}|{}|{}|{outcome}|{}|{}",
            before.get(),
            replay.run.pc().get(),
            replay.run.executed(),
            status_code(&replay.run)?,
            effects(&replay.store, &events)?,
            slots(&replay)?
        );
        if !rows.remove(row.as_str()) {
            return Err(format!(
                "got {row}, expected {:?}",
                rows.iter().find(|r| r.starts_with(&prefix))
            ));
        }
        if outcome != "Cut" {
            return Ok(());
        }
    }
    Err("loop failed to terminate within nine dispatches".into())
}
#[test]
fn loop_drive_replays_tlc_edges() -> Result<(), String> {
    let mut rows = FIXTURE.lines().collect::<std::collections::BTreeSet<_>>();
    if !rows.iter().copied().eq(FIXTURE.lines()) {
        return Err("noncanonical loop fixture".into());
    }
    let mut failures = Vec::new();
    for name in [
        "foreach_empty",
        "foreach_two",
        "foreach_limit",
        "reduce_empty",
        "reduce_two",
        "reduce_limit",
        "repeat_one",
        "repeat_two",
        "repeat_attempt",
    ] {
        if let Err(error) = drive(name, &mut rows) {
            failures.push(format!("{name}: {error}"));
        }
    }
    if !failures.is_empty() {
        return Err(failures.join("\n"));
    }
    if !rows.is_empty() {
        return Err(format!("unreplayed loop edges {rows:?}"));
    }
    Ok(())
}
