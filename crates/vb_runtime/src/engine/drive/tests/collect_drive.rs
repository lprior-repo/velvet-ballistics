#![forbid(unsafe_code)]

mod journal_cut;

use super::common::{cn, fin, mkr, mkwf};
use crate::engine::drive::drive_deterministic_full;
use crate::engine::types::{EvidenceCollector, EvidenceEvent, RetryPolicy, RuntimeSignal};
use crate::primitives::collect::{CollectFrameExtra, CollectPaginationState, CollectStates};
use std::collections::BTreeSet;
use vb_core::capability::CapabilitySet;
use vb_core::engine::StepBudget;
use vb_core::frame::{RunFrame, StepState};
use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::time::DeterministicTimeSource;
use vb_core::value::{SlotValue, Taint};
use vb_core::value_store::ValueStore;
use vb_core::workflow::{CompiledNodeKind, ErrorRouting};

const ROWS: &str = include_str!("../../../../tests/fixtures/collect_drive.txt");
const COLLECTOR: SlotIdx = SlotIdx::new(1);
const SOURCE: SlotIdx = SlotIdx::new(0);
const OUTPUT: SlotIdx = SlotIdx::new(2);

fn workflow(limit: u32) -> Result<vb_core::workflow::CompiledWorkflow, String> {
    let mut start = cn(
        0,
        Some(COLLECTOR.get()),
        None,
        CompiledNodeKind::CollectStart {
            source: SOURCE,
            limit: limit.into(),
            page_size: 1,
            body: StepIdx::new(1),
            done: StepIdx::new(4),
        },
    );
    start.routing.error = ErrorRouting::Handler {
        handler: StepIdx::new(5),
        error_slot: Some(OUTPUT),
    };
    mkwf(
        vec![
            start,
            cn(
                1,
                None,
                None,
                CompiledNodeKind::CollectPage {
                    collector_slot: COLLECTOR,
                    body: StepIdx::new(2),
                    done: StepIdx::new(4),
                },
            ),
            cn(2, None, Some(3), CompiledNodeKind::Nop),
            cn(
                3,
                None,
                None,
                CompiledNodeKind::CollectNext {
                    collector_slot: COLLECTOR,
                    body: StepIdx::new(1),
                    done: StepIdx::new(4),
                },
            ),
            cn(
                4,
                Some(OUTPUT.get()),
                Some(6),
                CompiledNodeKind::CollectFinish {
                    collector_slot: COLLECTOR,
                },
            ),
            fin(5, OUTPUT.get()),
            fin(6, OUTPUT.get()),
        ],
        3,
        &[SOURCE.get()],
    )
}

fn kind_name(kind: &CompiledNodeKind) -> Option<&'static str> {
    match kind {
        CompiledNodeKind::CollectStart { .. } => Some("CollectStart"),
        CompiledNodeKind::CollectPage { .. } => Some("CollectPage"),
        CompiledNodeKind::CollectNext { .. } => Some("CollectNext"),
        CompiledNodeKind::CollectFinish { .. } => Some("CollectFinish"),
        CompiledNodeKind::Nop => Some("Nop"),
        CompiledNodeKind::Finish { .. } => Some("Finish"),
        _ => None,
    }
}

fn scenario_items(case: &str) -> Result<(Vec<i64>, u32), String> {
    match case {
        "Paged" => Ok((vec![7, 9, 11], 10)),
        "Empty" => Ok((Vec::new(), 10)),
        "LimitRefusal" => Ok((vec![7, 9], 1)),
        other => Err(format!("unknown collect scenario {other}")),
    }
}

fn status_codes(run: &RunFrame) -> Result<String, String> {
    (0..run.step_count())
        .map(|raw| {
            let state = run
                .step_state(StepIdx::new(raw))
                .map_err(|error| format!("read step state {raw}: {error}"))?;
            Ok(match state {
                StepState::Pending => 'P',
                StepState::Succeeded => 'S',
                StepState::Failed => 'F',
                other => return Err(format!("unexpected step status {raw}: {other:?}")),
            })
        })
        .collect()
}

fn value_code(store: &ValueStore, value: SlotValue) -> Result<String, String> {
    match value {
        SlotValue::List(id) => {
            let items = store
                .list(id)
                .map_err(|error| format!("read list {id:?}: {error}"))?;
            let codes = items
                .iter()
                .map(|item| match item {
                    SlotValue::I64(value) => Ok(value.to_string()),
                    other => Err(format!("unexpected collect item {other:?}")),
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(format!("L({})", codes.join(",")))
        }
        SlotValue::I64(value) => Ok(format!("I64({value})")),
        other => Err(format!("unexpected slot value {other:?}")),
    }
}

fn slot_code(
    run: &RunFrame,
    store: &ValueStore,
    slot: SlotIdx,
) -> Result<(String, String), String> {
    match run.read_slot(slot) {
        Ok(value) => {
            let value = value_code(store, *value)?;
            let taint = format!(
                "{:?}",
                run.read_taint(slot).map_err(|error| error.to_string())?
            );
            Ok((value, taint))
        }
        Err(vb_core::CoreError::SlotUninitialized { .. }) => Ok(("-".into(), "-".into())),
        Err(error) => Err(format!("read slot {slot:?}: {error}")),
    }
}

fn state_code(state: Option<CollectPaginationState>) -> String {
    match state {
        None => "-".into(),
        Some(state) => format!(
            "C{},{},{},{},{},{},{},{},{},{}",
            state.run_id.get(),
            state.collector_slot.get(),
            state.source.get(),
            state.current_page.get(),
            state.cursor,
            state.page_size,
            state.item_count,
            state.limit,
            state
                .time_limit_ms
                .map_or_else(|| "-".into(), |ms| ms.to_string()),
            state.start_millis,
        ),
    }
}

fn event_code(events: &[EvidenceEvent], store: &ValueStore) -> Result<String, String> {
    events
        .iter()
        .map(|event| match event {
            EvidenceEvent::StepStarted { step } => Ok(format!("A{}", step.get())),
            EvidenceEvent::StepSucceeded { step, output } => Ok(format!(
                "Z{}:{}",
                step.get(),
                output.map_or_else(|| "-".to_owned(), |slot| slot.get().to_string())
            )),
            EvidenceEvent::StepFailed { step } => Ok(format!("F{}", step.get())),
            EvidenceEvent::SlotWritten {
                slot,
                value,
                taint,
                extra,
            } => {
                let value = value_code(store, *value)?;
                let extra = match extra {
                    None => "-".to_owned(),
                    Some(CollectFrameExtra::Pagination(state)) => format!(
                        "P{},{},{},{},{},{},{},{},{},{}",
                        state.run_id.get(),
                        state.collector_slot.get(),
                        state.source.get(),
                        state.current_page.get(),
                        state.cursor,
                        state.page_size,
                        state.item_count,
                        state.limit,
                        state
                            .time_limit_ms
                            .map_or_else(|| "-".into(), |ms| ms.to_string()),
                        state.start_millis
                    ),
                    Some(CollectFrameExtra::Finalization {
                        run_id,
                        collector_slot,
                    }) => {
                        format!("F{},{}", run_id.get(), collector_slot.get())
                    }
                };
                Ok(format!("W{}:{value}:{taint:?}:{extra}", slot.get()))
            }
        })
        .collect::<Result<Vec<_>, _>>()
        .map(|events| events.join(","))
}

fn initialize(
    case: &str,
) -> Result<
    (
        vb_core::workflow::CompiledWorkflow,
        RunFrame,
        ValueStore,
        CollectStates,
        EvidenceCollector,
    ),
    String,
> {
    let (items, limit) = scenario_items(case)?;
    let wf = workflow(limit)?;
    let mut run = mkr(wf.node_count(), wf.slot_count())?;
    let mut store = ValueStore::new();
    let item_values = items.into_iter().map(SlotValue::I64).collect::<Vec<_>>();
    let source = store
        .insert_list(item_values.into_boxed_slice())
        .map_err(|error| format!("insert source: {error}"))?;
    run.write_slot_with_taint(SOURCE, SlotValue::List(source), Taint::Secret)
        .map_err(|error| format!("write source: {error}"))?;
    Ok((
        wf,
        run,
        store,
        CollectStates::new(),
        EvidenceCollector::new(),
    ))
}

fn replay_target_edge(
    case: &str,
    wf: &vb_core::workflow::CompiledWorkflow,
    run: &mut RunFrame,
    store: &mut ValueStore,
    collect: &mut CollectStates,
    evidence: &mut EvidenceCollector,
    expected: &BTreeSet<String>,
) -> Result<(String, Vec<EvidenceEvent>), String> {
    let pc = run.pc();
    let node = wf
        .node(pc)
        .ok_or_else(|| format!("missing node at {pc:?}"))?;
    let kind = kind_name(&node.kind).ok_or_else(|| format!("not a collect node at {pc:?}"))?;
    let before_executed = run.executed();
    let before_state = collect.capture_state(run.run_id(), COLLECTOR);
    let mut budget = StepBudget::new(1);
    let signal = drive_deterministic_full(
        wf,
        run,
        &mut budget,
        store,
        &[],
        RetryPolicy::NEVER,
        evidence,
        collect,
        &CapabilitySet::empty(),
        1,
    )
    .map_err(|error| format!("drive {case} {kind} at {pc:?}: {error}"))?;
    let observed = match signal {
        RuntimeSignal::StepBudgetExhausted => "StepBudgetExhausted",
        RuntimeSignal::Finished(value)
            if value == *run.read_slot(OUTPUT).map_err(|error| error.to_string())? =>
        {
            "Finished"
        }
        other => return Err(format!("unexpected {case} {kind} signal {other:?}")),
    };
    if run.executed().checked_sub(before_executed) != Some(1) || budget.remaining() != 0 {
        return Err(format!("{case} {kind} expected one charged step"));
    }
    let (slot0, taint0) = slot_code(run, store, SOURCE)?;
    let (slot1, taint1) = slot_code(run, store, COLLECTOR)?;
    let (slot2, taint2) = slot_code(run, store, OUTPUT)?;
    let events = evidence.drain();
    let effects = event_code(&events, store)?;
    let row = format!(
        "{kind}|{case}|{}|{observed}|{}|{}|1>{}|{slot0}|{slot1}|{slot2}|{taint0}|{taint1}|{taint2}|{}|{}|{effects}|{}|{}",
        pc.get(),
        run.pc().get(),
        run.executed(),
        budget.remaining(),
        state_code(collect.capture_state(run.run_id(), COLLECTOR)),
        status_codes(run)?,
        collect.total_items_consumed(),
        collect.total_pages_delivered(),
    );
    if !expected.contains(&row) {
        return Err(format!("unexpected CollectDrive TLC row: {row}"));
    }
    if kind == "CollectNext" && before_state.is_some_and(|state| state.cursor < state.item_count) {
        for step in [1, 2, 3, 4] {
            if run
                .step_state(StepIdx::new(step))
                .map_err(|error| error.to_string())?
                != StepState::Pending
            {
                return Err(format!(
                    "productive CollectNext did not rearm owned region step {step}"
                ));
            }
        }
    }
    Ok((row, events))
}

fn drive_case(case: &str, expected: &BTreeSet<String>) -> Result<BTreeSet<String>, String> {
    let (wf, mut run, mut store, mut collect, mut evidence) = initialize(case)?;
    let mut actual = BTreeSet::new();
    let mut cut = journal_cut::PagedCut::default();
    for _ in 0..32 {
        let pc = run.pc();
        let node = wf
            .node(pc)
            .ok_or_else(|| format!("missing node at {pc:?}"))?;
        let (row, events) = replay_target_edge(
            case,
            &wf,
            &mut run,
            &mut store,
            &mut collect,
            &mut evidence,
            expected,
        )?;
        if case == "Paged"
            && !matches!(
                node.kind,
                CompiledNodeKind::CollectFinish { .. } | CompiledNodeKind::Finish { .. }
            )
        {
            cut.check(run.run_id(), &events, &collect)?;
        }
        if !actual.insert(row) {
            return Err(format!("duplicate {case} step at {pc:?}"));
        }
        if matches!(node.kind, CompiledNodeKind::Finish { .. }) {
            return Ok(actual);
        }
    }
    Err(format!("{case} exceeded bounded replay steps"))
}

#[test]
fn collect_drive_replays_tlc_edges() -> Result<(), String> {
    crate::primitives::collect::install_deterministic_time_source_for_test(
        DeterministicTimeSource::new(1_700_000_000_000),
    );
    let result = replay_collect_drive_fixture();
    crate::primitives::collect::restore_real_time_source_for_test();
    result
}

fn replay_collect_drive_fixture() -> Result<(), String> {
    let mut expected = BTreeSet::new();
    let mut previous: Option<&str> = None;
    let mut expected_kinds = BTreeSet::new();
    for row in ROWS.lines() {
        if row.is_empty() || previous.is_some_and(|prior| prior >= row) {
            return Err(format!(
                "CollectDrive fixture is empty, duplicated, or unsorted at {row:?}"
            ));
        }
        let kind = row
            .split_once('|')
            .map(|(kind, _)| kind)
            .ok_or_else(|| format!("malformed CollectDrive row {row:?}"))?;
        if !matches!(
            kind,
            "CollectStart" | "CollectPage" | "CollectNext" | "CollectFinish" | "Nop" | "Finish"
        ) {
            return Err(format!("unexpected CollectDrive node kind {kind}"));
        }
        expected_kinds.insert(kind.to_owned());
        expected.insert(row.to_owned());
        previous = Some(row);
    }
    if expected.is_empty() {
        return Err("CollectDrive TLC fixture is empty".into());
    }
    let mut actual = BTreeSet::new();
    for case in ["Paged", "Empty", "LimitRefusal"] {
        actual.extend(drive_case(case, &expected)?);
    }
    if actual != expected {
        let missing = expected.difference(&actual).cloned().collect::<Vec<_>>();
        let extra = actual.difference(&expected).cloned().collect::<Vec<_>>();
        return Err(format!(
            "CollectDrive TLC replay mismatch: missing={missing:?}, extra={extra:?}"
        ));
    }
    let actual_kinds = actual
        .iter()
        .filter_map(|row| row.split_once('|').map(|(kind, _)| kind.to_owned()))
        .collect::<BTreeSet<_>>();
    let required = [
        "CollectFinish",
        "CollectNext",
        "CollectPage",
        "CollectStart",
        "Nop",
        "Finish",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect::<BTreeSet<_>>();
    if actual_kinds != expected_kinds || actual_kinds != required {
        return Err(format!(
            "CollectDrive did not cover all four node kinds: {actual_kinds:?}"
        ));
    }
    Ok(())
}

#[test]
fn empty_page_replays_tlc_edges() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = include_str!("../../../../tests/fixtures/empty_page.txt");
    check_assert_eq!(fixture.lines().count(), 3);
    for row in fixture.lines() {
        let seed = row.split('|').next().ok_or("missing seed")?;
        let (_, mut run, mut store, mut states, _) = initialize("Empty")?;
        let page = store.insert_list([])?;
        run.write_slot(COLLECTOR, SlotValue::List(page))?;
        run.set_pc(StepIdx::new(3))?;
        let state = CollectPaginationState {
            run_id: run.run_id(),
            collector_slot: COLLECTOR,
            source: page,
            current_page: page,
            cursor: 0,
            page_size: 1,
            item_count: usize::from(seed == "Early"),
            limit: 1,
            time_limit_ms: None,
            start_millis: 10,
        };
        if seed != "Absent" {
            states.upsert(state)?;
        }
        let prior = states.clone();
        let before = run.clone();
        let result = crate::primitives::collect::collect_next(
            &mut run,
            &mut store,
            &mut states,
            COLLECTOR,
            StepIdx::new(1),
            StepIdx::new(4),
        );
        let verdict = match result {
            Ok(vb_core::EngineSignal::Continue) => "Done",
            Err(vb_core::EngineError::InvalidCompiledWorkflow {
                reason: "collect empty page before terminal cursor",
            }) => {
                check_assert_eq!(run, before);
                check_assert_eq!(states, prior);
                "Refused"
            }
            other => return Err(format!("unexpected empty page: {other:?}").into()),
        };
        let live = if states.capture_state(run.run_id(), COLLECTOR).is_some() {
            "TRUE"
        } else {
            "FALSE"
        };
        check_assert_eq!(
            format!(
                "{seed}|{verdict}|{live}|{}|{}",
                run.pc().get(),
                run.executed()
            ),
            row
        );
    }
    Ok(())
}
