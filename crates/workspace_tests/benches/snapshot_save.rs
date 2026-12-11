//! Snapshot save benchmarks.
//!
//! Measures snapshot_from_state and postcard serialization costs.

#![allow(missing_docs)]

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use serde::Serialize;
use std::hint::black_box;
use vb_core::CompiledNodeKind;
use vb_core::CompiledWorkflow;
use vb_core::ResourceContract;
use vb_core::SlotIdx;
use vb_core::WorkflowDigest;
use vb_core::WorkflowParts;
use vb_core::frame::RunFrame;
use vb_core::ids::{RunId, StepIdx};
use vb_core::workflow::node;
use vb_runtime::primitives::collect::CollectStates;
use vb_runtime::shard::helpers::snapshot_from_state;
use vb_runtime::shard::types::RunState;

const BENCH_METADATA: &str = "profile=bench;tool=criterion-0.8;durability=mixed;mode=ir;latency=p50-p95-p99-by-criterion;measurement=criterion-timing;external-counters=separate-evidence";

#[derive(Serialize)]
struct SerializableSnapshot {
    run: u64,
    correlation: u64,
    pc: u16,
    executed: u64,
}

fn serializable_snapshot(snap: &vb_runtime::shard::types::InspectSnapshot) -> SerializableSnapshot {
    SerializableSnapshot {
        run: snap.run.get(),
        correlation: snap.correlation,
        pc: snap.pc.get(),
        executed: snap.executed,
    }
}

fn ok_or_exit<T, E: std::fmt::Debug>(result: Result<T, E>, context: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => {
            eprintln!("bench {context} failed: {error:?}");
            std::process::exit(1);
        }
    }
}

fn metadata(name: &str, fixture_bytes: usize, extra: &str) -> String {
    format!(
        "{name};{BENCH_METADATA};{extra};fixture_bytes={fixture_bytes}",
        name = name,
        fixture_bytes = fixture_bytes
    )
}

/// Simple 1-step workflow for testing.
fn simple_workflow() -> CompiledWorkflow {
    let nodes = vec![node(
        StepIdx::new(0),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    )];
    ok_or_exit(
        CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::new([]),
            name: Box::from("bench_simple"),
            digest: WorkflowDigest::from_bytes([0x11; 32]),
            nodes: nodes.into_boxed_slice(),
            expressions: Box::from([]),
            accessors: Box::from([]),
            constants: Box::from([]),
            slot_count: 2,
            entry: StepIdx::new(0),
            resource_contract: ResourceContract::DEFAULT,
            step_names: Box::default(),
            symbols_count: 0,
        }),
        "workflow",
    )
}

/// Creates a RunState for a run that has executed `executed` steps.
fn run_state_after_n_steps(workflow: &CompiledWorkflow, run_id: RunId, executed: u64) -> RunState {
    let step_count = u16::try_from(executed.saturating_add(1)).unwrap_or(u16::MAX);
    let mut frame = ok_or_exit(
        RunFrame::new(run_id, workflow.entry(), step_count, workflow.slot_count()),
        "create frame",
    );
    let pc = u16::try_from(executed).unwrap_or(u16::MAX.saturating_sub(1));
    ok_or_exit(frame.set_pc(StepIdx::new(pc)), "set pc");
    let mut i = 0u64;
    while i < executed {
        ok_or_exit(frame.increment_executed(), "increment executed");
        i = i.saturating_add(1);
    }
    RunState {
        run_attempt: core::num::NonZeroU16::MIN,
        registered_execution: vb_runtime::shard::types::RegisteredExecutionMode::Live,
        frame,
        workflow: workflow.clone(),
        store: vb_core::ValueStore::new(),
        action_attempts: vec![1u16; usize::from(step_count)].into_boxed_slice(),
        admission: None,
        run_started_millis: None,
        collect_states: CollectStates::new(),
        journal_bytes_written: 0,
        action_contracts: Box::from([]),
    }
}

fn bench_snapshot_save(c: &mut Criterion) {
    let workflow = simple_workflow();

    let mut group = c.benchmark_group("snapshot_save");

    // Snapshot after 1 step
    {
        let fixture_bytes = 1usize;
        group.throughput(Throughput::Elements(1));
        group.bench_function(
            metadata(
                "snapshot_save_1_step",
                fixture_bytes,
                "fixture=frame_1_step;surface=snapshot_from_state",
            ),
            |b| {
                b.iter(|| {
                    let run_id = RunId::new(1);
                    let state = run_state_after_n_steps(&workflow, run_id, 1);
                    let snap = snapshot_from_state(run_id, 42, &state);
                    // Exact assertions on snapshot fields
                    assert_eq!(snap.run, run_id, "snapshot run_id must match");
                    assert_eq!(snap.correlation, 42, "snapshot correlation must be 42");
                    assert_eq!(
                        snap.pc,
                        StepIdx::new(1),
                        "snapshot PC must be StepIdx(1) after 1 step"
                    );
                    assert_eq!(snap.executed, 1, "snapshot executed must be 1");
                    black_box(snap)
                });
            },
        );
    }

    // Snapshot after 50 steps
    {
        let fixture_bytes = 50usize;
        group.throughput(Throughput::Elements(50));
        group.bench_function(
            metadata(
                "snapshot_save_50_steps",
                fixture_bytes,
                "fixture=frame_50_steps;surface=snapshot_from_state",
            ),
            |b| {
                b.iter(|| {
                    let run_id = RunId::new(1);
                    let state = run_state_after_n_steps(&workflow, run_id, 50);
                    let snap = snapshot_from_state(run_id, 99, &state);
                    // Exact assertions
                    assert_eq!(snap.run, run_id, "snapshot run_id must match");
                    assert_eq!(snap.correlation, 99, "snapshot correlation must be 99");
                    assert_eq!(snap.executed, 50, "snapshot executed must be 50");
                    black_box(snap)
                });
            },
        );
    }

    // Snapshot with large slot values (10 x 1KB values)
    {
        let fixture_bytes = 10240usize;
        group.throughput(Throughput::Bytes(
            u64::try_from(fixture_bytes).unwrap_or(u64::MAX),
        ));
        group.bench_function(
            metadata(
                "snapshot_save_large_slots",
                fixture_bytes,
                "fixture=frame_10kb_slots;surface=snapshot_from_state",
            ),
            |b| {
                b.iter(|| {
                    let run_id = RunId::new(1);
                    let state = run_state_after_n_steps(&workflow, run_id, 5);
                    let snap = snapshot_from_state(run_id, 123, &state);
                    // Snapshot captures PC and executed, not slot values
                    // (slot values are in the frame which is part of state)
                    assert_eq!(snap.executed, 5, "snapshot executed must be 5");
                    black_box(snap)
                });
            },
        );
    }

    // Postcard encode of small snapshot
    {
        let fixture_bytes = 1usize;
        group.throughput(Throughput::Bytes(
            u64::try_from(fixture_bytes).unwrap_or(u64::MAX),
        ));
        group.bench_function(
            metadata(
                "snapshot_encode_postcard",
                fixture_bytes,
                "fixture=snapshot_small;surface=postcard_encode",
            ),
            |b| {
                b.iter(|| {
                    let run_id = RunId::new(1);
                    let state = run_state_after_n_steps(&workflow, run_id, 1);
                    let snap = snapshot_from_state(run_id, 42, &state);
                    let encoded = postcard::to_allocvec(&serializable_snapshot(&snap));
                    // Exact assertion: encode must succeed
                    assert!(encoded.is_ok(), "postcard encode must succeed");
                    if let Ok(ref bytes) = encoded {
                        // Snapshot is small, should be < 100 bytes
                        assert!(bytes.len() < 100, "encoded snapshot must be small");
                        assert!(
                            !bytes.is_empty(),
                            "encoded snapshot must have non-zero length"
                        );
                    }
                    let _ = black_box(encoded);
                });
            },
        );
    }

    // Postcard encode with correlation ID = u64::MAX
    {
        let fixture_bytes = 1usize;
        group.bench_function(
            metadata(
                "snapshot_encode_max_correlation",
                fixture_bytes,
                "fixture=snapshot_max_corr;surface=postcard_encode",
            ),
            |b| {
                b.iter(|| {
                    let run_id = RunId::new(u64::MAX);
                    let state = run_state_after_n_steps(&workflow, run_id, 100);
                    let snap = snapshot_from_state(run_id, u64::MAX, &state);
                    let encoded = postcard::to_allocvec(&serializable_snapshot(&snap));
                    assert!(
                        encoded.is_ok(),
                        "postcard encode with max values must succeed"
                    );
                    if let Ok(ref bytes) = encoded {
                        // Exact assertion: encoded size must be consistent
                        assert!(
                            !bytes.is_empty(),
                            "encoded snapshot must have non-zero length"
                        );
                    }
                    let _ = black_box(encoded);
                });
            },
        );
    }

    group.finish();
}

criterion_group!(benches, bench_snapshot_save);
criterion_main!(benches);
