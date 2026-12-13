//! Allocation-gate probes for `quality-alloc alloc-check --suite hotpath`.
//!
//! Each probe runs one hot region inside an `#[inline(never)]` marker function.
//! The `quality-alloc` binary runs these tests under heaptrack and counts
//! allocations whose stacks contain the marker frame. Hot markers must record
//! zero allocations; the positive control must record at least one, proving
//! that capture and symbol resolution work.
//!
//! Test bodies return `Err` on setup or behavior failure, so libtest exits
//! nonzero. Fixtures are built outside the marker so only the hot region is
//! attributed to it.

#![forbid(unsafe_code)]

use std::hint::black_box;

use vb_core::{
    CompiledWorkflow, ConstValue, EngineSignal, ExprProgram, RunFrame, RunId, StepIdx, ValueStore,
};
use vb_ipc::{IPC_HEADER_LEN, IpcCommand, IpcFrameHeader};

const SMALL_WORKFLOW: &[u8] = b"version: velvet-ballistics/v1\nname: bench_minimal\nwhen:\n  manual: {}\nsteps:\n  - id: save_value\n    save:\n      output: saved\n      value: '1'\n  - id: done\n    finish:\n      result: saved\n";

const EXPR_ARITHMETIC: &str = "1 + 2 * 3";

const TRANSITION_RUNS: usize = 64;
const EXPR_ROUNDS: u64 = 64;
const IPC_ROUNDS: u64 = 64;

#[inline(never)]
fn qa_marker_hot_transition(
    plan: &CompiledWorkflow,
    runs: &mut [RunFrame],
    store: &mut ValueStore,
) -> usize {
    let mut continued = 0usize;
    for run in runs.iter_mut() {
        if matches!(
            vb_core::step_once(plan, run, store),
            Ok(EngineSignal::Continue)
        ) {
            continued = continued.saturating_add(1);
        }
    }
    continued
}

#[inline(never)]
fn qa_marker_hot_expr(
    program: &ExprProgram,
    constants: &[ConstValue],
    store: &mut ValueStore,
    rounds: u64,
) -> u64 {
    let mut evaluated = 0u64;
    for _ in 0..rounds {
        if vb_expr::eval_expr_program_with_store(program, &[], constants, store).is_ok() {
            evaluated = evaluated.saturating_add(1);
        }
    }
    evaluated
}

#[inline(never)]
fn qa_marker_hot_ipc_header(bytes: &[u8; IPC_HEADER_LEN], rounds: u64) -> u64 {
    let mut rejected = 0u64;
    for _ in 0..rounds {
        if vb_ipc::decode_frame_header(bytes).is_err() {
            rejected = rejected.saturating_add(1);
        }
    }
    rejected
}

#[inline(never)]
fn qa_marker_positive_control(capacity: usize) -> usize {
    let buffer: Vec<u64> = Vec::with_capacity(capacity);
    black_box(&buffer);
    buffer.capacity()
}

fn compiled_small_workflow() -> Result<CompiledWorkflow, String> {
    vb_compile::compile_workflow(SMALL_WORKFLOW).map_err(|error| format!("{error:?}"))
}

#[test]
fn hot_transition_probe() -> Result<(), String> {
    let plan = compiled_small_workflow()?;
    let mut runs = Vec::with_capacity(TRANSITION_RUNS);
    for raw in 1..=TRANSITION_RUNS {
        let run_id = RunId::new(u64::try_from(raw).map_err(|error| format!("run id: {error}"))?);
        let frame = vb_core::new_run_frame(run_id, &plan)
            .map_err(|error| format!("new_run_frame: {error:?}"))?;
        runs.push(frame);
    }
    let mut store = ValueStore::new();

    let continued = qa_marker_hot_transition(&plan, &mut runs, &mut store);

    if continued != TRANSITION_RUNS {
        return Err(format!(
            "expected {TRANSITION_RUNS} Continue signals, got {continued}"
        ));
    }
    if !runs.iter().all(|run| run.pc() == StepIdx::new(1)) {
        return Err("step_once did not advance every run to pc 1".to_owned());
    }
    Ok(())
}

#[test]
fn hot_expr_probe() -> Result<(), String> {
    let tokens = vb_expr::lexer::lex_expr(EXPR_ARITHMETIC)
        .map_err(|error| format!("lex_expr: {error:?}"))?;
    let ast = vb_expr::parser::parse_expr(&tokens)
        .map_err(|error| format!("parse_expr: {error:?}"))?;
    let mut constants = Vec::new();
    let program = vb_expr::compile_expr_with_pool(&ast, &mut constants)
        .map_err(|error| format!("compile_expr_with_pool: {error:?}"))?;
    let mut store = ValueStore::new();

    let evaluated = qa_marker_hot_expr(&program, &constants, &mut store, EXPR_ROUNDS);

    if evaluated != EXPR_ROUNDS {
        return Err(format!(
            "expected {EXPR_ROUNDS} successful evaluations, got {evaluated}"
        ));
    }
    Ok(())
}

#[test]
fn hot_ipc_header_probe() -> Result<(), String> {
    // Payload length u32::MAX exceeds MaxPayloadBytes::DEFAULT, so every decode must reject.
    let bytes = IpcFrameHeader::new(IpcCommand::SubmitRun, 0, 1, u32::MAX)
        .encode()
        .map_err(|error| format!("encode oversized header: {error:?}"))?;

    let rejected = qa_marker_hot_ipc_header(&bytes, IPC_ROUNDS);

    if rejected != IPC_ROUNDS {
        return Err(format!(
            "expected {IPC_ROUNDS} oversized-header rejections, got {rejected}"
        ));
    }
    Ok(())
}

#[test]
fn positive_control_probe() -> Result<(), String> {
    let capacity = qa_marker_positive_control(1024);
    if capacity < 1024 {
        return Err(format!("positive control capacity {capacity} below request"));
    }
    Ok(())
}
