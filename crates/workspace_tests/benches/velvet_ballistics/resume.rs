use super::{
    WallBencher, assert_latency_within_budget, bench_latency_budget_us, metadata,
    report_latency_budget_success,
};
use criterion::Criterion;
use std::hint::black_box;
use std::time::{Duration, Instant};
use vb_core::action::{
    ActionContract, ActionName, ActionOutputReady, ActionTicket, Idempotency, RetrySafety,
    SideEffect, compute_step_action_key,
};
use vb_core::workflow::node;
use vb_core::{
    ActionId, CompiledNodeKind, CompiledWorkflow, EngineSignal, RunFrame, RunId, SeqNo, SlotIdx,
    SlotValue, StepIdx, StepState, Taint, ValueStore, resume_action_completion, step_once,
};
use vb_runtime::primitives::wait_ask::ask_resume;
use vb_runtime::shard::helpers::{advance_after_timer_fire, make_run_state};
use vb_runtime::shard::{PendingTimer, PendingTimerKind, RunState};

const ASK_FIXTURE: &[u8] = b"resume_ask_frame:answer=0;output=1;next=1";
const ACTION_FIXTURE: &[u8] = b"resume_action:do=0;output=1;next=1;finish=1";
const TIMER_FIXTURE: &[u8] = b"resume_timer:wait_until=0;next=1;finish=0";
const ACTION_PAYLOAD: &[u8] = b"ok";
const ASK_ANSWER: i64 = 42;
const ACTION_RESULT: i64 = 7;
const ACTION_INPUT: i64 = 1;
const TIMER_DEADLINE_MS: i64 = 1_000;

type ActionFixture = (RunFrame, ActionTicket, ActionOutputReady);
type TimerFixture = (RunState, PendingTimer);

fn fail(benchmark: &str, stage: &str) -> ! {
    eprintln!("benchmark operation failed: benchmark={benchmark} stage={stage}");
    std::process::exit(1);
}

fn checked_resume_iter<T, R>(
    bencher: &mut WallBencher<'_>,
    benchmark: &str,
    mut setup: impl FnMut() -> Option<T>,
    mut resume: impl FnMut(&mut T) -> R,
    mut verify: impl FnMut(&T, R) -> bool,
) {
    bencher.iter_custom(|iterations| {
        let budget_us = bench_latency_budget_us();
        let mut total = Duration::ZERO;
        let mut max_elapsed = Duration::ZERO;
        for _ in 0..iterations {
            let Some(mut fixture) = setup() else {
                fail(benchmark, "setup");
            };
            let start = Instant::now();
            let outcome = black_box(resume(&mut fixture));
            let elapsed = start.elapsed();
            if !verify(&fixture, outcome) {
                fail(benchmark, "verify");
            }
            assert_latency_within_budget(benchmark, elapsed, budget_us);
            total = total.saturating_add(elapsed);
            max_elapsed = max_elapsed.max(elapsed);
        }
        report_latency_budget_success(benchmark, max_elapsed, budget_us);
        total
    });
}

fn ask_setup() -> Option<RunFrame> {
    let mut frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 2, 2).ok()?;
    frame
        .write_slot(SlotIdx::new(0), SlotValue::I64(ASK_ANSWER))
        .ok()?;
    Some(frame)
}

fn action_contract() -> ActionContract {
    ActionContract {
        id: ActionId::new(1),
        name: ActionName::from_static_infallible("resume-action"),
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 128,
        max_output_bytes: 8,
        timeout_ms: 1_000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::default(),
    }
}

fn workflow_with_input(name: &str, nodes: Vec<vb_core::CompiledNode>) -> Option<CompiledWorkflow> {
    CompiledWorkflow::try_from_parts(vb_core::WorkflowParts {
        name: name.into(),
        digest: vb_core::WorkflowDigest::from_bytes([0x33; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: nodes.into_boxed_slice(),
        input_slots: Box::new([vb_core::CompiledInputSlot {
            slot: SlotIdx::new(0),
            kind: vb_core::InputSlotKind::I64,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
        expressions: Box::default(),
        accessors: Box::default(),
        constants: Box::default(),
        step_names: Box::default(),
        symbols_count: 0,
        slot_count: 2,
        entry: StepIdx::ZERO,
        resource_contract: vb_core::ResourceContract::DEFAULT,
    })
    .ok()
}

fn action_workflow() -> Option<CompiledWorkflow> {
    workflow_with_input(
        "resume_action",
        vec![
            node(
                StepIdx::ZERO,
                CompiledNodeKind::Do {
                    action: ActionId::new(1),
                    input: SlotIdx::new(0),
                },
                Some(SlotIdx::new(1)),
                Some(StepIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(1),
                },
                None,
                None,
            ),
        ],
    )
}

fn action_fixture(workflow: &CompiledWorkflow) -> Option<ActionFixture> {
    let mut frame = RunFrame::new(
        RunId::new(1),
        workflow.entry(),
        workflow.node_count(),
        workflow.slot_count(),
    )
    .ok()?;
    frame
        .write_slot(SlotIdx::new(0), SlotValue::I64(ACTION_INPUT))
        .ok()?;
    let mut store = ValueStore::new();
    if !matches!(
        step_once(workflow, &mut frame, &mut store),
        Ok(EngineSignal::AwaitingAction)
    ) {
        return None;
    }
    let run = RunId::new(1);
    let seq = SeqNo::new(1);
    let action = ActionId::new(1);
    let ticket = ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq,
        action,
        run_attempt: 1,
        attempt: 1,
        idempotency_key: compute_step_action_key(run, 1, StepIdx::ZERO, seq, action),
        capacity: 1,
        fencing_token: 0,
    };
    let output = ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value: SlotValue::I64(ACTION_RESULT),
        taint: Taint::Clean,
        encoded_len: u32::try_from(ACTION_PAYLOAD.len()).ok()?,
    };
    Some((frame, ticket, output))
}

fn timer_workflow() -> Option<CompiledWorkflow> {
    workflow_with_input(
        "resume_timer",
        vec![
            node(
                StepIdx::ZERO,
                CompiledNodeKind::WaitUntil {
                    deadline_slot: SlotIdx::new(0),
                },
                None,
                Some(StepIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                None,
                None,
            ),
        ],
    )
}

fn timer_fixture(workflow: &CompiledWorkflow) -> Option<TimerFixture> {
    let mut state = make_run_state(workflow.clone(), RunId::new(1))?;
    state
        .frame
        .write_slot(SlotIdx::new(0), SlotValue::I64(TIMER_DEADLINE_MS))
        .ok()?;
    if !matches!(
        step_once(&state.workflow, &mut state.frame, &mut state.store),
        Ok(EngineSignal::AwaitingWait)
    ) {
        return None;
    }
    let timer = PendingTimer {
        step: StepIdx::ZERO,
        kind: PendingTimerKind::Wait,
        generation: 1,
        deadline: Instant::now(),
    };
    Some((state, timer))
}

pub(super) fn benches(c: &mut Criterion) {
    let Some(action_wf) = action_workflow() else {
        fail("resume_action", "workflow");
    };
    let Some(timer_wf) = timer_workflow() else {
        fail("resume_timer", "workflow");
    };
    let contract = action_contract();
    let mut group = c.benchmark_group("resume");
    group.bench_function(
        metadata(
            "ask_answer_resume",
            ASK_FIXTURE,
            "fixture=ask_frame;surface=wait_ask",
        ),
        |b| {
            checked_resume_iter(
                b,
                "ask_answer_resume",
                ask_setup,
                |frame| {
                    ask_resume(
                        frame,
                        SlotIdx::new(0),
                        Some(SlotIdx::new(1)),
                        Some(StepIdx::new(1)),
                        StepIdx::ZERO,
                    )
                },
                |frame, outcome| {
                    matches!(outcome, Ok(EngineSignal::Continue))
                        && frame.pc() == StepIdx::new(1)
                        && frame
                            .read_slot(SlotIdx::new(1))
                            .is_ok_and(|value| *value == SlotValue::I64(ASK_ANSWER))
                },
            );
        },
    );
    group.bench_function(
        metadata(
            "action_complete_resume",
            ACTION_FIXTURE,
            "fixture=do_then_finish;surface=action_lifecycle",
        ),
        |b| {
            checked_resume_iter(
                b,
                "action_complete_resume",
                || action_fixture(&action_wf),
                |(frame, ticket, output)| {
                    resume_action_completion(
                        &action_wf,
                        frame,
                        *ticket,
                        *output,
                        ACTION_PAYLOAD,
                        &contract,
                    )
                },
                |(frame, _, _), outcome| {
                    matches!(outcome, Ok((EngineSignal::Continue, _)))
                        && frame.pc() == StepIdx::new(1)
                        && frame
                            .read_slot(SlotIdx::new(1))
                            .is_ok_and(|value| *value == SlotValue::I64(ACTION_RESULT))
                },
            );
        },
    );
    group.bench_function(
        metadata(
            "wait_timer_resume",
            TIMER_FIXTURE,
            "fixture=wait_until;surface=timer_fire",
        ),
        |b| {
            checked_resume_iter(
                b,
                "wait_timer_resume",
                || timer_fixture(&timer_wf),
                |(state, timer)| advance_after_timer_fire(state, *timer),
                |(state, _), outcome| {
                    matches!(outcome, Ok(()))
                        && state.frame.pc() == StepIdx::new(1)
                        && matches!(
                            state.frame.step_state(StepIdx::ZERO),
                            Ok(StepState::Succeeded)
                        )
                },
            );
        },
    );
    group.finish();
}
